const std = @import("std");
const windows = std.os.windows;

const ProxyConfig = extern struct {
    auto_detect: windows.BOOL = .FALSE,
    pac_url: ?windows.PWSTR = null,
    proxy: ?windows.PWSTR = null,
    bypass: ?windows.PWSTR = null,
};

extern "winhttp" fn WinHttpGetIEProxyConfigForCurrentUser(config: *ProxyConfig) callconv(.winapi) windows.BOOL;
extern "kernel32" fn GlobalFree(memory: *anyopaque) callconv(.winapi) ?*anyopaque;

pub fn apply(allocator: std.mem.Allocator, env: *std.process.Environ.Map) !void {
    if (env.contains("HTTP_PROXY") or env.contains("HTTPS_PROXY")) return;

    var config: ProxyConfig = .{};
    defer {
        if (config.pac_url) |value| _ = GlobalFree(value);
        if (config.proxy) |value| _ = GlobalFree(value);
        if (config.bypass) |value| _ = GlobalFree(value);
    }
    if (!WinHttpGetIEProxyConfigForCurrentUser(&config).toBool()) return;
    const proxy = config.proxy orelse return;
    const value = std.unicode.utf16LeToUtf8Alloc(allocator, std.mem.span(proxy)) catch return;
    defer allocator.free(value);

    const proxies = parse(value);
    if (proxies.http) |address| try setProxy(env, allocator, "HTTP_PROXY", address);
    if (proxies.https) |address| try setProxy(env, allocator, "HTTPS_PROXY", address);
    if (env.contains("NO_PROXY")) return;
    const bypass = config.bypass orelse return;
    const bypass_utf8 = std.unicode.utf16LeToUtf8Alloc(allocator, std.mem.span(bypass)) catch return;
    defer allocator.free(bypass_utf8);
    for (bypass_utf8) |*byte| {
        if (byte.* == ';') byte.* = ',';
    }
    try env.put("NO_PROXY", bypass_utf8);
}

const Proxies = struct { http: ?[]const u8 = null, https: ?[]const u8 = null };

fn parse(value: []const u8) Proxies {
    var result: Proxies = .{};
    var entries = std.mem.tokenizeAny(u8, value, "; \t\r\n");
    while (entries.next()) |entry| {
        if (std.mem.indexOfScalar(u8, entry, '=')) |index| {
            const scheme = entry[0..index];
            const address = entry[index + 1 ..];
            if (address.len == 0) continue;
            if (std.ascii.eqlIgnoreCase(scheme, "http")) result.http = address;
            if (std.ascii.eqlIgnoreCase(scheme, "https")) result.https = address;
        } else {
            if (result.http == null) result.http = entry;
            if (result.https == null) result.https = entry;
        }
    }
    return result;
}

fn setProxy(env: *std.process.Environ.Map, allocator: std.mem.Allocator, key: []const u8, address: []const u8) !void {
    if (std.mem.indexOf(u8, address, "://") != null) return env.put(key, address);
    const url = try std.fmt.allocPrint(allocator, "http://{s}", .{address});
    defer allocator.free(url);
    try env.put(key, url);
}

test "Windows manual proxy supports a shared address and protocol-specific entries" {
    const shared = parse("127.0.0.1:7897");
    try std.testing.expectEqualStrings("127.0.0.1:7897", shared.http.?);
    try std.testing.expectEqualStrings("127.0.0.1:7897", shared.https.?);
    const split = parse("http=proxy:8000; HTTPS=proxy:8080;ftp=proxy:21");
    try std.testing.expectEqualStrings("proxy:8000", split.http.?);
    try std.testing.expectEqualStrings("proxy:8080", split.https.?);
    try std.testing.expectEqual(null, parse("http=;ftp=proxy:21").https);
}
