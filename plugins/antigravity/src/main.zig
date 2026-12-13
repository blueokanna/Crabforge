const std = @import("std");
const acp = @import("acp.zig");
const usage = @import("usage.zig");
const Io = std.Io;
const Value = std.json.Value;
const field = acp.field;
const Operation = enum { login, logout, inspect, complete };

fn accountOperation(name: []const u8) !Operation {
    const operation = std.meta.stringToEnum(Operation, name) orelse return error.InvalidInvocation;
    if (operation == .complete) return error.AccountOnly;
    return operation;
}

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

    fn run(self: *Server, init: std.process.Init) !void {
        const args = try init.minimal.args.toSlice(self.allocator);
        if (args.len != 3) return error.InvalidInvocation;
        const operation = try accountOperation(args[2]);
        const root = init.environ_map.get("CRABFORGE_SUBSCRIPTION_DIRECTORY") orelse return error.InvalidInvocation;
        if (!std.fs.path.isAbsolute(root) or !std.fs.path.isAbsolute(args[1])) return error.InvalidInvocation;
        var buffer: [8192]u8 = undefined;
        var reader = Io.File.stdin().readerStreaming(init.io, &buffer);
        const input = reader.interface.allocRemaining(self.allocator, .limited(64 * 1024)) catch |err| switch (err) {
            error.StreamTooLong => return error.InvalidRequest,
            else => return err,
        };
        const request = acp.parse(self.allocator, input) catch return error.InvalidRequest;
        if (request != .object) return error.InvalidRequest;

        const runtime = try acp.Runtime.init(init.io, self.allocator, init.environ_map, args[1], root);
        defer runtime.deinit();
        var client = try runtime.open();
        defer client.close();
        const capabilities = try client.initialize();
        if (operation == .logout) {
            if (field(field(field(capabilities, "agentCapabilities"), "auth"), "logout") != .object) return error.LogoutUnavailable;
            _ = try client.call("logout", acp.empty_object);
            return self.success(acp.empty_object);
        }

        const session = client.session() catch |err| retry: {
            if (err != error.SignInRequired) return err;
            if (operation == .inspect) return self.success(.{ .connected = false });
            if (!canAuthenticate(capabilities, "oauth-personal")) return error.BrowserAuthUnavailable;
            try client.authenticate("oauth-personal");
            break :retry try client.session();
        };
        const id = try acp.sessionId(session);
        const selector = try acp.modelOption(session);
        const models = try acp.models(self.allocator, selector);
        switch (operation) {
            .logout => unreachable,
            .login => {
                _ = try client.call("session/close", .{ .sessionId = id });
                try self.success(acp.empty_object);
            },
            .inspect => {
                _ = try client.call("session/close", .{ .sessionId = id });
                client.close();
                const ids = try self.allocator.alloc([]const u8, models.len);
                for (ids, models) |*model_id, model| model_id.* = model.id;
                const catalog_only = std.mem.eql(u8, init.environ_map.get("CRABFORGE_SUBSCRIPTION_CATALOG_ONLY") orelse "", "1");
                const report = if (catalog_only) Value.null else runtime.usage() catch Value.null;
                const quotas = usage.quotas(self.allocator, report, models) catch |err| switch (err) {
                    error.TooManyQuotaWindows => &.{},
                    else => return err,
                };
                if (std.mem.eql(u8, init.environ_map.get("CRABFORGE_SUBSCRIPTION_MODEL_LABELS") orelse "", "1")) {
                    var labels = Value{ .object = .{} };
                    for (models) |model| {
                        if (model.name.len > 0 and model.name.len <= 512) {
                            try labels.object.put(self.allocator, model.id, .{ .string = model.name });
                        }
                    }
                    return self.success(.{ .connected = true, .models = ids, .model_labels = labels, .quotas = quotas });
                }
                try self.success(.{ .connected = true, .models = ids, .quotas = quotas });
            },
            .complete => unreachable,
        }
    }

    fn head(self: *Server, status: u16, retryable: bool, retry_after: ?u32) !void {
        self.head_sent = true;
        try self.line(.{ .version = 1, .status = status, .retryable = retryable, .retry_after = retry_after });
        try self.writer.flush();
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
            error.UnsupportedLocation => .{ .status = 400, .code = "antigravity_unsupported_location", .message = "User location is not supported by Antigravity. Check Google account eligibility and the configured network, or use another upstream.", .retry = true },
            error.InvalidArgument => .{ .status = 400, .code = "antigravity_invalid_argument", .message = "Antigravity returned INVALID_ARGUMENT for this turn." },
            error.SignInRequired => .{ .status = 401, .message = "Sign in to this Antigravity account.", .retry = true },
            error.AccessDenied => .{ .status = 403, .message = "Google denied access to Antigravity for this account.", .retry = true },
            error.QuotaExhausted => .{ .status = 429, .message = "Antigravity reported quota exhaustion for this model.", .retry = true, .delay = 60 },
            error.ModelUnavailable => .{ .status = 503, .message = "The requested model is unavailable for this Antigravity account.", .retry = true },
            error.IncompatibleAgy => .{ .status = 503, .message = "Antigravity CLI 1.5.18 or later with ACP protocol 1 is required." },
            error.AgyUnavailable => .{ .status = 503, .message = "The official Antigravity CLI could not be started." },
            error.BrowserAuthUnavailable => .{ .status = 503, .message = "This Antigravity CLI does not expose browser authorization over ACP." },
            error.LogoutUnavailable => .{ .status = 503, .message = "This Antigravity CLI does not expose sign-out over ACP." },
            error.AccountOnly => .{ .status = 403, .message = "Use the official agy client for personal Antigravity sessions." },
            error.InvalidInvocation, error.InvalidRequest => .{ .status = 400, .message = "Invalid Antigravity account operation." },
            error.InvalidAcpFrame => .{ .status = 502, .message = "Antigravity returned an invalid or oversized ACP frame." },
            else => .{ .status = 502, .message = "Antigravity did not complete the ACP operation." },
        };
        try self.head(detail.status, detail.retry, detail.delay);
        try self.line(.{ .@"error" = .{ .code = detail.code, .message = detail.message } });
    }
};

fn canAuthenticate(capabilities: Value, method: []const u8) bool {
    for (acp.items(field(capabilities, "authMethods"))) |entry| {
        if (acp.is(field(entry, "id"), method)) return true;
    }
    return false;
}

test "inference is refused before profile access or process startup" {
    try std.testing.expectError(error.AccountOnly, accountOperation("complete"));
    try std.testing.expectEqual(Operation.logout, try accountOperation("logout"));
    const caps = try std.json.parseFromSlice(Value, std.testing.allocator, "{\"authMethods\":[{\"id\":\"oauth-personal\"}]}", .{});
    defer caps.deinit();
    try std.testing.expect(canAuthenticate(caps.value, "oauth-personal"));
    try std.testing.expect(!canAuthenticate(caps.value, "terminal-login"));
}
