const std = @import("std");
const p = @import("protocol.zig");
const Io = std.Io;
const windows = @import("builtin").os.tag == .windows;

pub fn childEnv(a: p.Allocator, parent: *const p.Env, provider: p.Provider, home: []const u8) !p.Env {
    var env = p.Env.init(a);
    errdefer env.deinit();
    for ([_][]const u8{
        "PATH",            "SystemRoot",      "WINDIR",                   "TEMP",       "TMP",         "TMPDIR",   "LANG",      "LC_ALL",     "LC_CTYPE",    "DISPLAY",  "XAUTHORITY",
        "WAYLAND_DISPLAY", "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS", "HTTP_PROXY", "HTTPS_PROXY", "NO_PROXY", "ALL_PROXY", "http_proxy", "https_proxy", "no_proxy", "all_proxy",
    }) |key| if (parent.get(key)) |value| try env.put(key, value);
    const user_home = parent.get(if (windows) "USERPROFILE" else "HOME");
    if (user_home) |path| if (!std.fs.path.isAbsolute(path)) return error.InvalidInvocation;
    try env.put("HOME", user_home orelse home);
    if (windows) {
        try env.put("USERPROFILE", user_home orelse home);
        for ([_][]const u8{ "APPDATA", "LOCALAPPDATA" }) |key| {
            if (user_home != null and parent.contains(key)) {
                try env.put(key, parent.get(key).?);
            } else {
                const path = try std.fs.path.join(a, &.{ home, key });
                defer a.free(path);
                try env.put(key, path);
            }
        }
    }
    const keys: []const []const u8 = switch (provider) {
        .workbuddy => &.{ "CODEBUDDY_API_KEY", "CODEBUDDY_INTERNET_ENVIRONMENT" },
        .qoder => &.{"QODER_PERSONAL_ACCESS_TOKEN"},
        .trae => &.{"TRAECLI_PERSONAL_ACCESS_TOKEN"},
        .kiro, .opencode_zen_free => &.{},
        .zcode => unreachable,
    };
    for (keys) |key| if (parent.get(key)) |value| {
        if (value.len != 0) try env.put(key, value);
    };
    return env;
}

pub const Runtime = struct {
    ctx: p.Context,
    env: p.Env,
    cwd: []const u8,
    provider: p.Provider,

    pub fn init(ctx: p.Context, provider: p.Provider) !Runtime {
        const home = try std.fs.path.join(ctx.a, &.{ ctx.root, "home" });
        const cwd = try std.fs.path.join(ctx.a, &.{ ctx.root, "workspace" });
        const permissions: Io.Dir.Permissions = if (windows) .default_dir else .fromMode(0o700);
        var directory = try Io.Dir.cwd().createDirPathOpen(ctx.io, cwd, .{ .permissions = permissions });
        defer directory.close(ctx.io);
        var profile = try Io.Dir.cwd().createDirPathOpen(ctx.io, home, .{ .permissions = permissions });
        defer profile.close(ctx.io);
        if (windows) {
            for ([_][]const u8{ "APPDATA", "LOCALAPPDATA" }) |key| {
                if (!ctx.env.contains("USERPROFILE") or !ctx.env.contains(key)) try profile.createDirPath(ctx.io, key);
            }
        }
        if (provider == .opencode_zen_free) {
            var config = try directory.createFileAtomic(ctx.io, "opencode.jsonc", .{ .replace = true });
            defer config.deinit(ctx.io);
            try config.file.writeStreamingAll(ctx.io,
                \\{"permissions":[{"action":"*","resource":"*","effect":"deny"}]}
            );
            try config.replace(ctx.io);
        }
        return .{ .ctx = ctx, .env = try childEnv(ctx.a, ctx.env, provider, home), .cwd = cwd, .provider = provider };
    }

    pub fn spawn(self: *const Runtime) !std.process.Child {
        const exe = self.ctx.runtime;
        const argv: []const []const u8 = switch (self.provider) {
            .workbuddy => &.{ exe, "--acp", "--strict-mcp-config", "--disallowedTools", "Read", "Write", "Edit", "Bash", "Glob", "Grep", "WebFetch", "WebSearch", "Task" },
            .qoder => &.{ exe, "--acp", "--strict-mcp-config", "--tools", "" },
            .trae => &.{ exe, "--permission-mode", "default", "acp", "serve" },
            .kiro => &.{ exe, "acp", "--agent-engine=v3", "--workspace-trust=untrusted" },
            .opencode_zen_free => &.{ exe, "acp" },
            .zcode => unreachable,
        };
        return std.process.spawn(self.ctx.io, .{
            .argv = argv,
            .cwd = .{ .path = self.cwd },
            .environ_map = &self.env,
            .stdin = .pipe,
            .stdout = .pipe,
            .stderr = .ignore,
            .create_no_window = true,
        }) catch return error.CliUnavailable;
    }

    pub fn signIn(self: *Runtime) !void {
        const exe = self.ctx.runtime;
        const argv: []const []const u8 = switch (self.provider) {
            .qoder => &.{ exe, "login" },
            .trae => if (self.env.contains("TRAECLI_PERSONAL_ACCESS_TOKEN")) &.{ exe, "login", "--with-trae-pat" } else &.{ exe, "login" },
            else => return error.SignInRequired,
        };
        var child = std.process.spawn(self.ctx.io, .{
            .argv = argv,
            .cwd = .{ .path = self.cwd },
            .environ_map = &self.env,
            .stdin = .ignore,
            .stdout = .ignore,
            .stderr = .ignore,
            .create_no_window = true,
        }) catch return error.CliUnavailable;
        defer child.kill(self.ctx.io);
        const result = try child.wait(self.ctx.io);
        if (result != .exited or result.exited != 0) return error.SignInRequired;
    }
};
