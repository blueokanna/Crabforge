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
    const prompt = if (ctx.op == .complete) try ctx.request.prompt(ctx.a) else "";
    var runtime = try Runtime.init(ctx, provider);
    defer runtime.env.deinit();
    const trae_pat = runtime.hasTraePat();
    if (trae_pat and ctx.op == .login) try runtime.signIn();
    const zen = if (provider == .opencode_zen_free) try @import("api.zig").zen(ctx) else null;
    session(&runtime, zen, prompt) catch |err| {
        if (err != error.SignInRequired or ctx.op != .login or ctx.out.submitted or trae_pat or runtime.env.contains("QODER_PERSONAL_ACCESS_TOKEN")) return err;
        try runtime.signIn();
        try session(&runtime, zen, prompt);
    };
}

fn session(runtime: *Runtime, zen: ?Value, prompt: []const u8) !void {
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
    var turn = Turn{ .ctx = ctx, .session = id, .created = Io.Clock.real.now(ctx.io).toSeconds() };
    if (!eq(catalog.current, model)) {
        if (catalog.config) |config| {
            const changed = try client.call("session/set_config_option", .{ .sessionId = id, .configId = config, .value = model }, &turn);
            const option = try @import("catalog.zig").modelOption(changed);
            if (!eq(text(get(option, "currentValue")), model) or !eq(text(get(option, "id")), config)) return error.ModelUnavailable;
        } else {
            const changed = try client.call("session/set_model", .{ .sessionId = id, .modelId = model }, &turn);
            if (changed.object.contains("currentModelId") and !eq(text(get(changed, "currentModelId")), model)) return error.ModelUnavailable;
        }
    }
    const result = try client.call("session/prompt", .{ .sessionId = id, .prompt = .{.{ .type = "text", .text = prompt }} }, &turn);
    try turn.finish(result);
}

pub const Client = struct {
    a: p.Allocator,
    reader: *Io.Reader,
    writer: *Io.Writer,
    id: i64 = 0,
    budget: p.Budget = .{ .bytes = 64 * 1024 * 1024, .lines = 65_536 },
    callbacks: usize = 128,

    fn send(self: *Client, frame: anytype) !void {
        try std.json.Stringify.value(frame, .{}, self.writer);
        try self.writer.writeByte('\n');
        try self.writer.flush();
    }

    pub fn call(self: *Client, method: []const u8, params: anytype, turn: ?*Turn) !Value {
        // Do not submit a turn if setup has already exhausted the reply budget.
        if (self.budget.lines == 0 or self.budget.bytes == 0) return error.StreamTooLong;
        if (eq(method, "session/prompt")) {
            const active = turn orelse return error.InvalidRequest;
            try active.ctx.out.beginSubmission();
        }
        self.id += 1;
        try self.send(.{ .jsonrpc = "2.0", .id = self.id, .method = method, .params = params });
        var frames = std.heap.ArenaAllocator.init(std.heap.page_allocator);
        defer frames.deinit();
        while (try self.budget.read(self.reader, frames.allocator())) |bytes| {
            defer _ = frames.reset(.{ .retain_with_limit = 64 * 1024 });
            const frame = try p.parseFrame(frames.allocator(), bytes, self.a);
            if (!eq(text(get(frame, "jsonrpc")), "2.0")) return error.InvalidResponse;
            const id = get(frame, "id");
            if (frame.object.contains("method")) {
                const name = text(get(frame, "method"));
                if (name.len == 0 or frame.object.contains("error") or frame.object.contains("result")) return error.InvalidResponse;
                if (frame.object.contains("id")) {
                    if (self.callbacks == 0) return error.StreamTooLong;
                    self.callbacks -= 1;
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
            return get(frame, "result");
        }
        return error.InterruptedResponse;
    }
};
