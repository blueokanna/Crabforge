const std = @import("std");
const p = @import("protocol.zig");
const Io = std.Io;
const runtime = @import("runtime.zig");

pub fn run(init: std.process.Init, comptime provider: p.Provider) !void {
    var buffer: [8192]u8 = undefined;
    var stdout = Io.File.stdout().writerStreaming(init.io, &buffer);
    var out = p.Output{ .writer = &stdout.interface };
    dispatch(init, provider, &out) catch |err| try out.reject(provider, err);
    try out.writer.flush();
}

fn dispatch(init: std.process.Init, comptime provider: p.Provider, out: *p.Output) !void {
    const a = init.arena.allocator();
    const args = try init.minimal.args.toSlice(a);
    const cli = provider != .zcode;
    if (args.len != (if (cli) 3 else 2)) return error.InvalidInvocation;
    const op = std.meta.stringToEnum(p.Operation, args[args.len - 1]) orelse return error.InvalidInvocation;
    const root = init.environ_map.get("CRABFORGE_SUBSCRIPTION_DIRECTORY") orelse return error.InvalidInvocation;
    if (!runtime.absolute(root) or (cli and !runtime.absolute(args[1]))) return error.InvalidInvocation;
    var buffer: [8192]u8 = undefined;
    var stdin = Io.File.stdin().readerStreaming(init.io, &buffer);
    const limit: usize = if (op == .complete) 16 * 1024 * 1024 else 64 * 1024;
    const input = stdin.interface.allocRemaining(a, .limited(limit)) catch return error.InvalidRequest;
    const ctx = p.Context{ .a = a, .io = init.io, .env = init.environ_map, .root = root, .runtime = if (cli) args[1] else "", .op = op, .request = try p.Request.read(a, op, input), .out = out };

    // Unlink locally without deleting the user's CLI login or changing an external key.
    var directory = try runtime.accountDir(.cwd(), init.io, root);
    defer directory.close(init.io);
    const marker = ".adapter-disconnected";
    if (op == .logout) {
        var file = try directory.createFileAtomic(init.io, marker, .{ .replace = true });
        defer file.deinit(init.io);
        try file.replace(init.io);
        return out.success(p.empty);
    }
    if (op != .login) {
        if (directory.access(init.io, marker, .{ .follow_symlinks = false })) {
            if (op == .inspect) return out.success(.{ .connected = false });
            return error.SignInRequired;
        } else |e| if (e != error.FileNotFound) return e;
    }

    const Adapter = struct {
        fn invoke(context: p.Context) anyerror!void {
            if (cli) return @import("acp.zig").execute(context, provider);
            return @import("api.zig").execute(context);
        }
    };
    const Work = union(enum) { result: anyerror!void, timer: Io.Cancelable!void };
    var queue: [2]Work = undefined;
    var race = Io.Select(Work).init(init.io, &queue);
    defer race.cancelDiscard();
    const seconds: i64 = switch (op) {
        .login => 240,
        .complete => 290,
        else => 22,
    };
    try race.concurrent(.timer, Io.sleep, .{ init.io, .fromSeconds(seconds), .awake });
    try race.concurrent(.result, Adapter.invoke, .{ctx});
    switch (try race.await()) {
        .timer => return error.Timeout,
        .result => |result| result catch |err| {
            if (op == .inspect and err == error.SignInRequired) return out.success(.{ .connected = false });
            return err;
        },
    }
    if (op == .login) {
        directory.deleteFile(init.io, marker) catch |err| if (err != error.FileNotFound) return err;
        try out.success(p.empty);
    }
}
