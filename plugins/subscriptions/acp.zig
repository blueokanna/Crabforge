const std = @import("std");
const p = @import("protocol.zig");
const Io = std.Io;
const Value = p.Value;
const get = p.get;
const text = p.text;
const eq = p.eq;
const Catalog = @import("catalog.zig").Catalog;
const Runtime = @import("runtime.zig").Runtime;
const Turn = @import("turn.zig").Turn;
const usage = @import("usage.zig");

pub fn execute(ctx: p.Context, comptime provider: p.Provider) !void {
    if (ctx.op == .complete) _ = try ctx.request.prompt();
    var runtime = try Runtime.init(ctx, provider);
    defer runtime.env.deinit();
    const trae_pat = provider == .trae and runtime.env.contains("TRAECLI_PERSONAL_ACCESS_TOKEN");
    if (trae_pat and ctx.op == .login) try runtime.signIn();
    if (provider == .trae) _ = runtime.env.swapRemove("TRAECLI_PERSONAL_ACCESS_TOKEN");
    const zen = if (provider == .opencode_zen_free) try @import("api.zig").zen(ctx) else null;
    session(&runtime, zen) catch |err| {
        if (err != error.SignInRequired or ctx.op != .login or trae_pat or runtime.env.contains("QODER_PERSONAL_ACCESS_TOKEN")) return err;
        try runtime.signIn();
        try session(&runtime, zen);
    };
}

fn session(runtime: *Runtime, zen: ?Value) !void {
    const ctx = runtime.ctx;
    var child = try runtime.spawn();
    defer child.kill(ctx.io);
    var buf: [16 * 1024]u8 = undefined;
    var output = child.stdout.?.readerStreaming(ctx.io, &buf);
    var input_buf: [8192]u8 = undefined;
    var input = child.stdin.?.writerStreaming(ctx.io, &input_buf);
    var client = Client{ .a = ctx.a, .reader = &output.interface, .writer = &input.interface };
    const caps = try client.call("initialize", .{
        .protocolVersion = 1,
        .clientInfo = .{ .name = "crabforge", .version = "1.0.0" },
        .clientCapabilities = p.empty,
    }, null);
    const version = get(caps, "protocolVersion");
    if (version != .integer or version.integer != 1) return error.InvalidResponse;
    const start = try client.call("session/new", .{ .cwd = runtime.cwd, .mcpServers = [_]Value{} }, null);
    const id = text(get(start, "sessionId"));
    if (id.len == 0 or id.len > 512) return error.InvalidResponse;
    const catalog = try Catalog.read(ctx.a, start, zen);
    if (ctx.op == .login) return;
    if (ctx.op == .inspect) {
        var quotas: []const usage.Quota = &.{};
        if (runtime.provider == .kiro and usage.advertised(caps) and !eq(ctx.env.get("CRABFORGE_SUBSCRIPTION_CATALOG_ONLY") orelse "", "1")) {
            const report = client.call(usage.method, p.empty, null) catch |err| switch (err) {
                error.SignInRequired, error.AccessDenied, error.Canceled => return err,
                else => Value.null,
            };
            quotas = try usage.quotas(ctx.a, report);
        }
        return ctx.out.success(.{ .connected = true, .models = catalog.models.items, .model_labels = catalog.labels, .rates = catalog.rates, .quotas = quotas });
    }
    const model = ctx.request.model;
    if (!catalog.has(model)) return error.ModelUnavailable;
    if (!eq(catalog.current, model)) {
        if (catalog.config) |config| {
            const changed = try client.call("session/set_config_option", .{ .sessionId = id, .configId = config, .value = model }, null);
            const option = @import("catalog.zig").modelOption(changed);
            if (!eq(text(get(option, "currentValue")), model) or !eq(text(get(option, "id")), config)) return error.ModelUnavailable;
        } else {
            _ = try client.call("session/set_model", .{ .sessionId = id, .modelId = model }, null);
        }
    }
    const content = try ctx.request.prompt();
    // A leading slash can invoke a CLI command or skill instead of sending a message.
    const prompt = if (std.mem.startsWith(u8, std.mem.trimStart(u8, content, " \t\r\n"), "/")) try std.mem.concat(ctx.a, u8, &.{ "User message:\n", content }) else content;
    var turn = Turn{ .ctx = ctx, .session = id, .created = Io.Clock.real.now(ctx.io).toSeconds() };
    ctx.out.submitted = true;
    const result = try client.call("session/prompt", .{ .sessionId = id, .prompt = .{.{ .type = "text", .text = prompt }} }, &turn);
    try turn.finish(result);
}

pub const Client = struct {
    a: p.Allocator,
    reader: *Io.Reader,
    writer: *Io.Writer,
    id: i64 = 0,

    fn send(self: *Client, frame: anytype) !void {
        try std.json.Stringify.value(frame, .{}, self.writer);
        try self.writer.writeByte('\n');
        try self.writer.flush();
    }

    pub fn call(self: *Client, method: []const u8, params: anytype, turn: ?*Turn) !Value {
        self.id += 1;
        try self.send(.{ .jsonrpc = "2.0", .id = self.id, .method = method, .params = params });
        var frames = std.heap.ArenaAllocator.init(std.heap.page_allocator);
        defer frames.deinit();
        var total: usize = 0;
        while (try p.line(self.reader, frames.allocator())) |bytes| {
            defer _ = frames.reset(.{ .retain_with_limit = 64 * 1024 });
            total += bytes.len + 1;
            if (total > 64 * 1024 * 1024) return error.StreamTooLong;
            const frame = try p.parse(frames.allocator(), bytes);
            if (!eq(text(get(frame, "jsonrpc")), "2.0")) return error.InvalidResponse;
            const id = get(frame, "id");
            if (frame.object.contains("method")) {
                const name = text(get(frame, "method"));
                if (name.len == 0 or frame.object.contains("error") or frame.object.contains("result")) return error.InvalidResponse;
                if (frame.object.contains("id")) {
                    if (id != .integer and (id != .string or id.string.len > 512)) return error.InvalidResponse;
                    if (eq(name, "session/request_permission")) {
                        try self.send(.{ .jsonrpc = "2.0", .id = id, .result = .{ .outcome = .{ .outcome = "cancelled" } } });
                    } else try self.send(.{ .jsonrpc = "2.0", .id = id, .@"error" = .{ .code = -32601, .message = "Unsupported client capability" } });
                } else if (turn != null and eq(name, "session/update")) try turn.?.update(get(frame, "params"));
                continue;
            }
            if (id != .integer or id.integer != self.id or frame.object.contains("error") == frame.object.contains("result")) return error.InvalidResponse;
            if (frame.object.contains("error")) {
                const failure = get(frame, "error");
                const code = get(failure, "code");
                if (code != .integer) return error.InvalidResponse;
                if (code.integer == -32000) return error.SignInRequired;
                const status = get(get(failure, "data"), "status");
                if (status == .integer) return p.failure(status.integer);
                if (code.integer == -32602) return error.RequestRejected;
                return error.AcpRejected;
            }
            if (get(frame, "result") != .object) return error.InvalidResponse;
            return get(try p.parse(self.a, bytes), "result");
        }
        return error.InterruptedResponse;
    }
};
