const std = @import("std");
const p = @import("protocol.zig");
const Io = std.Io;
const windows = @import("builtin").os.tag == .windows;

pub fn absolute(path: []const u8) bool {
    if (!windows) return std.fs.path.isAbsolute(path);
    const drive_path = if (std.mem.startsWith(u8, path, "\\\\?\\")) path[4..] else path;
    return drive_path.len >= 3 and std.ascii.isAlphabetic(drive_path[0]) and
        std.fs.path.getWin32PathType(u8, drive_path) == .drive_absolute and
        std.mem.findScalar(u8, drive_path[2..], ':') == null;
}

pub fn validRuntime(path: []const u8) bool {
    return absolute(path) and (!windows or std.ascii.eqlIgnoreCase(std.fs.path.extension(path), ".exe"));
}

pub fn accountDir(parent: Io.Dir, io: Io, path: []const u8) !Io.Dir {
    var dir = try parent.openDir(io, path, .{ .follow_symlinks = false });
    errdefer dir.close(io);
    // Windows can successfully open a reparse point itself.
    if (windows and (try dir.stat(io)).kind != .directory) return error.InvalidInvocation;
    return dir;
}

fn privateDir(parent: Io.Dir, io: Io, name: []const u8) !Io.Dir {
    const permissions: Io.Dir.Permissions = if (windows) .default_dir else .fromMode(0o700);
    parent.createDir(io, name, permissions) catch |err| if (err != error.PathAlreadyExists) return err;
    return accountDir(parent, io, name);
}

fn credential(provider: p.Provider) ?[]const u8 {
    return switch (provider) {
        .workbuddy => "CODEBUDDY_API_KEY",
        .qoder => "QODER_PERSONAL_ACCESS_TOKEN",
        .trae => "TRAECLI_PERSONAL_ACCESS_TOKEN",
        .kiro, .opencode_zen_free => null,
        .zcode => unreachable,
    };
}

pub fn childEnv(a: p.Allocator, parent: *const p.Env, provider: p.Provider, home: []const u8) !p.Env {
    var env = p.Env.init(a);
    errdefer env.deinit();
    for ([_][]const u8{
        "PATH",            "SystemRoot",      "WINDIR",                   "LANG",       "LC_ALL",      "LC_CTYPE", "DISPLAY",   "XAUTHORITY",
        "WAYLAND_DISPLAY", "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS", "HTTP_PROXY", "HTTPS_PROXY", "NO_PROXY", "ALL_PROXY", "http_proxy",
        "https_proxy",     "no_proxy",        "all_proxy",
    }) |key| if (parent.get(key)) |value| try env.put(key, value);
    const scratch = try std.fs.path.join(a, &.{ home, "runtime" });
    defer a.free(scratch);
    for ([_][]const u8{ "TEMP", "TMP", "TMPDIR" }) |key| try env.put(key, scratch);
    var user_home = parent.get(if (windows) "USERPROFILE" else "HOME");
    if (credential(provider)) |key| {
        if (parent.get(key)) |value| {
            if (value.len != 0) {
                if (value.len > 4096) return error.InvalidInvocation;
                for (value) |c| if (c < 33 or c > 126) return error.InvalidInvocation;
                // Never combine a supplied account token with someone else's CLI profile.
                user_home = null;
                if (provider != .trae) try env.put(key, value);
            }
        }
    }
    if (user_home) |path| if (!absolute(path)) return error.InvalidInvocation;
    try env.put("HOME", user_home orelse home);
    if (windows) {
        try env.put("USERPROFILE", user_home orelse home);
        for ([_][]const u8{ "APPDATA", "LOCALAPPDATA" }) |key| {
            if (user_home != null and parent.contains(key)) {
                const path = parent.get(key).?;
                if (!absolute(path)) return error.InvalidInvocation;
                try env.put(key, path);
            } else {
                const path = try std.fs.path.join(a, &.{ home, key });
                defer a.free(path);
                try env.put(key, path);
            }
        }
    }
    if (provider == .workbuddy) {
        const key = "CODEBUDDY_INTERNET_ENVIRONMENT";
        if (parent.get(key)) |value| if (value.len != 0) try env.put(key, value);
    }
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
        if (!validRuntime(ctx.runtime)) return error.InvalidInvocation;
        const exe = Io.Dir.cwd().statFile(ctx.io, ctx.runtime, .{}) catch return error.CliUnavailable;
        if (exe.kind != .file) return error.CliUnavailable;
        var env = try childEnv(ctx.a, ctx.env, provider, home);
        errdefer env.deinit();
        var root = try accountDir(.cwd(), ctx.io, ctx.root);
        defer root.close(ctx.io);
        var directory = try privateDir(root, ctx.io, "workspace");
        defer directory.close(ctx.io);
        var profile = try privateDir(root, ctx.io, "home");
        defer profile.close(ctx.io);
        var scratch = try privateDir(profile, ctx.io, "runtime");
        scratch.close(ctx.io);
        if (windows) {
            for ([_][]const u8{ "APPDATA", "LOCALAPPDATA" }) |key| {
                if (p.eq(env.get("HOME").?, home) or !ctx.env.contains(key)) {
                    var appdata = try privateDir(profile, ctx.io, key);
                    appdata.close(ctx.io);
                }
            }
        }
        if (provider == .opencode_zen_free) {
            var config = try directory.createFileAtomic(ctx.io, "opencode.jsonc", .{ .replace = true });
            defer config.deinit(ctx.io);
            try config.file.writeStreamingAll(ctx.io,
                \\{"permissions":[{"action":"*","resource":"*","effect":"deny"}],"policies":[
                \\{"action":"provider.use","resource":"*","effect":"deny"},
                \\{"action":"provider.use","resource":"opencode","effect":"allow"},
                \\{"action":"tool.use","resource":"*","effect":"deny"},
                \\{"action":"mcp.use","resource":"*","effect":"deny"},
                \\{"action":"skill.use","resource":"*","effect":"deny"},
                \\{"action":"plugin.use","resource":"*","effect":"deny"},
                \\{"action":"websearch.use","resource":"*","effect":"deny"}]}
            );
            try config.replace(ctx.io);
        }
        return .{ .ctx = ctx, .env = env, .cwd = cwd, .provider = provider };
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

    pub fn hasTraePat(self: *const Runtime) bool {
        if (self.provider != .trae) return false;
        const value = self.ctx.env.get(credential(.trae).?) orelse return false;
        return value.len != 0;
    }

    pub fn signIn(self: *Runtime) !void {
        if (self.ctx.op != .login or self.ctx.out.submitted) return error.SignInRequired;
        const key = credential(.trae).?;
        if (self.hasTraePat()) try self.env.put(key, self.ctx.env.get(key).?);
        defer _ = self.env.swapRemove(key);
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
