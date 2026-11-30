const std = @import("std");
const acp = @import("acp.zig");
const usage = @import("usage.zig");
const Io = std.Io;
const Value = std.json.Value;
const field = acp.field;
const text = acp.text;
const max_prompt = 128 * 1024;
const max_reply = 2 * 1024 * 1024;

const Operation = enum { login, logout, inspect, complete };

pub fn main(init: std.process.Init) !void {
    const allocator = init.arena.allocator();
    var buffer: [8192]u8 = undefined;
    var output = Io.File.stdout().writerStreaming(init.io, &buffer);
    var server = Server{ .allocator = allocator, .writer = &output.interface };
    server.run(init) catch |err| {
        if (server.head_sent) return err;
        try server.reject(err);
    };
    try server.writer.flush();
}

const Server = struct {
    allocator: std.mem.Allocator,
    writer: *Io.Writer,
    head_sent: bool = false,
    submitted: bool = false,

    fn run(self: *Server, init: std.process.Init) !void {
        const args = try init.minimal.args.toSlice(self.allocator);
        if (args.len != 3) return error.InvalidInvocation;
        const operation = std.meta.stringToEnum(Operation, args[2]) orelse return error.InvalidInvocation;
        const root = init.environ_map.get("CRABFORGE_SUBSCRIPTION_DIRECTORY") orelse return error.InvalidInvocation;
        if (!std.fs.path.isAbsolute(root) or !std.fs.path.isAbsolute(args[1])) return error.InvalidInvocation;
        var buffer: [8192]u8 = undefined;
        var reader = Io.File.stdin().readerStreaming(init.io, &buffer);
        const input = try reader.interface.allocRemaining(self.allocator, .limited(max_prompt * 6 + 4096));
        const request = acp.parse(self.allocator, input) catch return error.InvalidRequest;
        if (request != .object) return error.InvalidRequest;

        const runtime = try acp.Runtime.init(init.io, self.allocator, init.environ_map, args[1], root);
        var client = try runtime.open();
        defer client.close();
        const capabilities = try client.initialize();
        if (operation == .logout) {
            if (field(field(field(capabilities, "agentCapabilities"), "auth"), "logout") != .object) return error.LogoutUnavailable;
            _ = try client.call("logout", .{});
            return self.success(.{});
        }

        client.authenticate("terminal-login") catch |err| {
            switch (err) {
                error.SignInRequired => switch (operation) {
                    .inspect => return self.success(.{ .connected = false }),
                    .login => {
                        if (!canAuthenticate(capabilities, "oauth-personal")) return error.BrowserAuthUnavailable;
                        try client.authenticate("oauth-personal");
                    },
                    else => return err,
                },
                else => return err,
            }
        };
        const session = client.session() catch |err| {
            if (operation == .inspect and err == error.SignInRequired) return self.success(.{ .connected = false });
            return err;
        };
        const id = try acp.sessionId(session);
        const selector = try acp.modelOption(session);
        const models = try acp.models(self.allocator, selector);
        switch (operation) {
            .logout => unreachable,
            .login => {
                _ = try client.call("session/close", .{ .sessionId = id });
                try self.success(.{});
            },
            .inspect => {
                _ = try client.call("session/close", .{ .sessionId = id });
                client.close();
                const ids = try self.allocator.alloc([]const u8, models.len);
                for (ids, models) |*model_id, model| model_id.* = model.id;
                const report = runtime.usage() catch Value.null;
                try self.success(.{ .connected = true, .models = ids, .quotas = try usage.quotas(self.allocator, report, models) });
            },
            .complete => try self.complete(&client, id, selector, models, request),
        }
    }

    fn complete(self: *Server, client: *acp.Client, id: []const u8, selector: Value, models: []const acp.Model, request: Value) !void {
        const model = text(field(request, "model"));
        const stream = field(request, "stream");
        const messages = acp.items(field(request, "messages"));
        if (messages.len != 1 or !acp.is(field(messages[0], "role"), "user")) return error.InvalidRequest;
        const prompt = text(field(messages[0], "content"));
        if (prompt.len == 0 or prompt.len > max_prompt) return error.InvalidRequest;
        for (models) |entry| {
            if (std.mem.eql(u8, entry.id, model)) break;
        } else return error.ModelUnavailable;
        if (!acp.is(field(selector, "currentValue"), model)) {
            const config_id = text(field(selector, "id"));
            if (config_id.len == 0) return error.ModelSelectorUnavailable;
            const updated = try client.call("session/set_config_option", .{ .sessionId = id, .configId = config_id, .value = model });
            const effective = try acp.modelOption(updated);
            if (!acp.is(field(effective, "currentValue"), model)) return error.ModelUnavailable;
        }
        var response = Completion{
            .server = self,
            .stream = stream == .bool and stream.bool,
            .model = model,
            .created = @intCast(Io.Clock.real.now(client.runtime.io).toSeconds()),
        };
        var random: [12]u8 = undefined;
        client.runtime.io.random(&random);
        response.id = try std.fmt.allocPrint(self.allocator, "chatcmpl-{x}", .{&random});
        self.submitted = true;
        const result = try client.exchange("session/prompt", .{ .sessionId = id, .prompt = .{.{ .type = "text", .text = prompt }} }, id, .{
            .context = &response,
            .write = Completion.append,
        });
        if (response.warning()) |err| return err;
        const stop = field(result, "stopReason");
        const finish = if (acp.is(stop, "max_tokens")) "length" else if (acp.is(stop, "end_turn")) "stop" else return error.IncompleteTurn;
        try response.finish(finish);
    }

    fn head(self: *Server, status: u16, retryable: bool, retry_after: ?u32) !void {
        try self.line(.{ .version = 1, .status = status, .retryable = retryable, .retry_after = retry_after });
        try self.writer.flush();
        self.head_sent = true;
    }

    fn line(self: *Server, value: anytype) !void {
        try std.json.Stringify.value(value, .{}, self.writer);
        try self.writer.writeByte('\n');
    }

    fn success(self: *Server, body: anytype) !void {
        try self.head(200, false, null);
        try self.line(body);
    }

    fn reject(self: *Server, err: anyerror) !void {
        const detail: struct { status: u16, message: []const u8, code: ?[]const u8 = null, retry: bool = false, delay: ?u32 = null } = switch (err) {
            error.UnsupportedLocation => .{ .status = 400, .code = "antigravity_unsupported_location", .message = "FAILED_PRECONDITION (code 400): User location is not supported for the API use." },
            error.InvalidArgument => .{ .status = 400, .code = "antigravity_invalid_argument", .message = "Antigravity returned INVALID_ARGUMENT for this turn." },
            error.SignInRequired => .{ .status = 401, .message = "Sign in to this Antigravity account.", .retry = true },
            error.AccessDenied => .{ .status = 403, .message = "Google denied access to Antigravity for this account.", .retry = true },
            error.QuotaExhausted => .{ .status = 429, .message = "Antigravity reported quota exhaustion for this model.", .retry = true, .delay = 60 },
            error.ModelUnavailable => .{ .status = 503, .message = "The requested model is unavailable for this Antigravity account.", .retry = true },
            error.IncompatibleAgy => .{ .status = 503, .message = "Antigravity CLI 1.5.18 or later with ACP protocol 1 is required." },
            error.AgyUnavailable => .{ .status = 503, .message = "The official Antigravity CLI could not be started." },
            error.BrowserAuthUnavailable => .{ .status = 503, .message = "This Antigravity CLI does not expose browser authorization over ACP." },
            error.LogoutUnavailable => .{ .status = 503, .message = "This Antigravity CLI does not expose sign-out over ACP." },
            error.InvalidInvocation, error.InvalidRequest, error.StreamTooLong => .{ .status = 400, .message = "Invalid Antigravity plugin command or text prompt." },
            else => .{ .status = 502, .message = "Antigravity did not complete the ACP operation." },
        };
        try self.head(detail.status, detail.retry and !self.submitted, detail.delay);
        try self.line(.{ .@"error" = .{ .code = detail.code, .message = detail.message } });
    }
};

fn canAuthenticate(capabilities: Value, method: []const u8) bool {
    for (acp.items(field(capabilities, "authMethods"))) |entry| {
        if (acp.is(field(entry, "id"), method)) return true;
    }
    return false;
}

const Completion = struct {
    server: *Server,
    stream: bool,
    model: []const u8,
    created: u64,
    id: []const u8 = "",
    count: usize = 0,
    pending: std.ArrayList(u8) = .empty,

    fn append(context: *anyopaque, chunk: []const u8) !void {
        const self: *Completion = @ptrCast(@alignCast(context));
        if (chunk.len == 0) return;
        if (chunk.len > max_reply - self.count) return error.ReplyTooLong;
        self.count += chunk.len;
        if (self.server.head_sent) return self.event(.{ .content = chunk }, null);
        try self.pending.appendSlice(self.server.allocator, chunk);
        if (self.stream) try self.flushPending(false);
    }

    fn flushPending(self: *Completion, finished: bool) !void {
        if (self.server.head_sent) return;
        const pending = std.mem.trimStart(u8, self.pending.items, " \r\n\t");
        if (std.mem.startsWith(u8, pending, "⚠")) {
            if (self.warning()) |err| return err;
            if (!finished and pending.len < 512 and std.mem.indexOfScalar(u8, pending, '\n') == null) return;
        } else if (!finished and pending.len == 0) return;
        if (!self.stream) return;
        try self.server.head(200, false, null);
        try self.event(.{ .role = "assistant" }, null);
        if (self.pending.items.len != 0) try self.event(.{ .content = self.pending.items }, null);
        self.pending.clearRetainingCapacity();
    }

    fn warning(self: *const Completion) ?anyerror {
        const pending = std.mem.trimStart(u8, self.pending.items, " \r\n\t");
        if (!std.mem.startsWith(u8, pending, "⚠")) return null;
        return acp.failure(pending);
    }

    fn finish(self: *Completion, reason: []const u8) !void {
        try self.flushPending(true);
        if (self.stream) {
            try self.event(Value{ .object = .{} }, reason);
            try self.server.writer.writeAll("data: [DONE]\n\n");
        } else {
            try self.server.success(.{
                .id = self.id,
                .object = "chat.completion",
                .created = self.created,
                .model = self.model,
                .choices = .{.{ .index = 0, .message = .{ .role = "assistant", .content = self.pending.items }, .finish_reason = reason }},
            });
        }
    }

    fn event(self: *Completion, delta: anytype, reason: ?[]const u8) !void {
        try self.server.writer.writeAll("data: ");
        try self.server.line(.{
            .id = self.id,
            .object = "chat.completion.chunk",
            .created = self.created,
            .model = self.model,
            .choices = .{.{ .index = 0, .delta = delta, .finish_reason = reason }},
        });
        try self.server.writer.writeByte('\n');
        try self.server.writer.flush();
    }
};

test "terminal SSE chunk has an empty delta object" {
    const allocator = std.testing.allocator;
    var output = Io.Writer.Allocating.init(allocator);
    defer output.deinit();
    var server = Server{ .allocator = allocator, .writer = &output.writer };
    var completion = Completion{ .server = &server, .stream = true, .model = "fixture/model", .created = 0 };
    try completion.finish("stop");
    try std.testing.expect(std.mem.indexOf(u8, output.written(), "\"delta\":{},\"finish_reason\":\"stop\"") != null);
    try std.testing.expect(std.mem.endsWith(u8, output.written(), "data: [DONE]\n\n"));
}
