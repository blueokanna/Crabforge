const std = @import("std");
const p = @import("protocol.zig");
const get = p.get;
const text = p.text;
const eq = p.eq;
const Value = p.Value;

const zen_catalog = "https://opencode.ai/inference/v1/models";
const global_api = "https://api.z.ai/api/paas/v4/";
const china_api = "https://open.bigmodel.cn/api/paas/v4/";

pub const Credentials = struct {
    base: []const u8,
    key: []const u8,
    model: []const u8,

    pub fn read(env: *const p.Env) !Credentials {
        const global = env.get("ZAI_API_KEY") orelse "";
        const china = env.get("ZHIPU_API_KEY") orelse "";
        if (global.len == 0 and china.len == 0) return error.SignInRequired;
        if (global.len != 0 and china.len != 0) return error.InvalidCredentials;
        const key = if (global.len != 0) global else china;
        const model = env.get("ZCODE_MODEL") orelse return error.InvalidCredentials;
        if (!p.validModel(model) or key.len > 4096) return error.InvalidCredentials;
        for (key) |c| if (c < 33 or c > 126) return error.InvalidCredentials;
        return .{ .base = if (global.len != 0) global_api else china_api, .key = key, .model = model };
    }
};

pub fn zen(ctx: p.Context) !Value {
    if (@import("builtin").os.tag == .windows) return @import("zen_windows.zig").catalog(ctx.a);
    return fetch(ctx, null);
}

pub fn execute(ctx: p.Context) !void {
    const auth = try Credentials.read(ctx.env);
    if (ctx.op == .complete and !eq(ctx.request.model, auth.model)) return error.ModelUnavailable;
    const result = try fetch(ctx, auth);
    if (ctx.op == .complete) {
        if (ctx.request.stream) return;
        const choices = p.items(get(result, "choices"));
        if (choices.len == 0) return error.InvalidResponse;
        for (choices) |choice| if (get(choice, "message") != .object) return error.InvalidResponse;
        return ctx.out.success(result);
    }
    try verifyTokenizer(result);
    if (ctx.op == .inspect) try ctx.out.success(.{ .connected = true, .models = .{auth.model}, .quotas = [_]Value{} });
}

pub fn verifyTokenizer(result: Value) !void {
    const tokens = get(get(result, "usage"), "prompt_tokens");
    if (get(result, "error") != .null or text(get(result, "id")).len == 0 or tokens != .integer or tokens.integer <= 0) return error.InvalidResponse;
}

fn fetch(ctx: p.Context, credentials: ?Credentials) !Value {
    const chat = credentials != null and ctx.op == .complete;
    const endpoint = if (credentials) |auth| try std.mem.concat(ctx.a, u8, &.{ auth.base, if (chat) "chat/completions" else "tokenizer" }) else zen_catalog;
    var client = std.http.Client{ .io = ctx.io, .allocator = std.heap.page_allocator, .read_buffer_size = 32 * 1024 };
    defer client.deinit();
    var headers = std.http.Client.Request.Headers{ .user_agent = .{ .override = "Crabforge/1" }, .accept_encoding = .{ .override = "identity" } };
    if (credentials) |auth| {
        headers.authorization = .{ .override = try std.mem.concat(ctx.a, u8, &.{ "Bearer ", auth.key }) };
        headers.content_type = .{ .override = "application/json" };
    }
    var req = client.request(if (credentials != null) .POST else .GET, try std.Uri.parse(endpoint), .{
        .headers = headers,
        .keep_alive = false,
        .redirect_behavior = .not_allowed,
    }) catch return error.UpstreamUnavailable;
    defer req.deinit();
    if (credentials) |auth| {
        if (chat) {
            // Forward the validated request verbatim, including exact numeric parameters.
            const payload = ctx.request.raw;
            req.transfer_encoding = .{ .content_length = payload.len };
            try ctx.out.beginSubmission();
            var body_writer = try req.sendBodyUnflushed(&.{});
            try body_writer.writer.writeAll(payload);
            try body_writer.end();
            try req.connection.?.flush();
        } else {
            const payload = try std.json.Stringify.valueAlloc(ctx.a, .{
                .model = auth.model,
                .messages = .{.{ .role = "user", .content = "Hello" }},
            }, .{});
            try req.sendBodyComplete(payload);
        }
    } else try req.sendBodiless();
    var response = try req.receiveHead(&.{});
    if (response.head.status != .ok) {
        var headers_it = response.head.iterateHeaders();
        while (headers_it.next()) |header| {
            if (std.ascii.eqlIgnoreCase(header.name, "retry-after")) {
                const seconds = std.fmt.parseInt(u32, header.value, 10) catch continue;
                if (seconds > 0 and seconds <= 86400) ctx.out.retry_after = seconds;
            }
        }
        return p.failure(@backingInt(response.head.status));
    }
    if (response.head.content_encoding != .identity) return error.InvalidResponse;
    var transfer: [16 * 1024]u8 = undefined;
    const reader = response.reader(&transfer);
    if (chat and ctx.request.stream) {
        try stream(reader, ctx.out);
        return .null;
    }
    const body = try reader.allocRemaining(ctx.a, .limited(if (chat) p.max_reply else 4 * 1024 * 1024));
    const result = try p.parse(ctx.a, body);
    if (result != .object or get(result, "error") != .null) return error.InvalidResponse;
    return result;
}

pub fn stream(reader: *std.Io.Reader, out: *p.Output) !void {
    var seen = false;
    var first = true;
    var budget = p.Budget{ .bytes = p.max_reply, .lines = 196_608 };
    var arena = std.heap.ArenaAllocator.init(std.heap.page_allocator);
    defer arena.deinit();
    var data: std.ArrayList(u8) = .empty;
    defer data.deinit(std.heap.page_allocator);
    while (try budget.read(reader, arena.allocator())) |raw| {
        defer _ = arena.reset(.{ .retain_with_limit = 64 * 1024 });
        var line = std.mem.trimEnd(u8, raw, "\r");
        if (first and std.mem.startsWith(u8, line, "\xef\xbb\xbf")) line = line[3..];
        first = false;
        if (line.len != 0) {
            if (line[0] == ':') continue;
            const end = std.mem.findScalar(u8, line, ':') orelse line.len;
            const field = line[0..end];
            var value = if (end < line.len) line[end + 1 ..] else "";
            if (value.len != 0 and value[0] == ' ') value = value[1..];
            if (eq(field, "event")) {
                if (std.ascii.eqlIgnoreCase(std.mem.trim(u8, value, " \t"), "error")) return error.InvalidResponse;
                continue;
            }
            if (eq(field, "id") or eq(field, "retry")) continue;
            if (!eq(field, "data")) return error.InvalidResponse;
            if (data.items.len + value.len + 1 > p.max_frame) return error.StreamTooLong;
            try data.appendSlice(std.heap.page_allocator, value);
            try data.append(std.heap.page_allocator, '\n');
            continue;
        }
        // Dispatch only complete events. EOF never commits a partial event.
        if (data.items.len == 0) continue;
        defer data.clearRetainingCapacity();
        const payload = std.mem.trim(u8, data.items, " \t\r\n");
        if (eq(payload, "[DONE]")) {
            if (!seen) return error.InvalidResponse;
            return out.done();
        }
        const event = try p.parse(arena.allocator(), payload);
        if (event != .object or get(event, "error") != .null) return error.InvalidResponse;
        const choices = get(event, "choices");
        if (event.object.contains("choices") and choices != .array) return error.InvalidResponse;
        if (p.items(choices).len != 0) {
            for (p.items(choices)) |choice| if (get(choice, "delta") != .object) return error.InvalidResponse;
            seen = true;
        } else if (get(event, "usage") != .object or !seen) return error.InvalidResponse;
        try out.event(event);
    }
    return error.InterruptedResponse;
}

fn zero(number: Value) bool {
    return switch (number) {
        .integer => number.integer == 0,
        .float => number.float == 0,
        else => false,
    };
}

pub fn isFree(model: Value) bool {
    if (!eq(text(get(model, "owned_by")), "opencode") or !eq(text(get(model, "type")), "chat")) return false;
    const cost = get(model, "cost");
    const rates = get(cost, "text");
    const input = get(rates, "input");
    const output = get(rates, "output");
    if (!zero(get(input, "price")) or !zero(get(output, "price"))) return false;
    // Never assume an unknown billing dimension or a new pricing tier is free.
    if (cost.object.count() != 1 or rates.object.count() != 2 or output.object.count() != 1) return false;
    if (!input.object.contains("cache")) return input.object.count() == 1;
    const cache = get(input, "cache");
    if (input.object.count() != 2 or cache != .object) return false;
    for (cache.object.values()) |price| if (!zero(price)) return false;
    return true;
}
