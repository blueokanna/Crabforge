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
    if (configured(env, "HTTP_PROXY") and configured(env, "HTTPS_PROXY")) return;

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
    const bypass = if (config.bypass) |raw|
        std.unicode.utf16LeToUtf8Alloc(allocator, std.mem.span(raw)) catch return
    else
        null;
    defer if (bypass) |raw| allocator.free(raw);
    try applyManual(allocator, env, value, bypass orelse "");
}

fn configured(env: *const std.process.Environ.Map, key: []const u8) bool {
    const value: []const u8 = env.get(key) orelse "";
    return value.len != 0;
}

fn applyManual(allocator: std.mem.Allocator, env: *std.process.Environ.Map, value: []const u8, bypass: []const u8) !void {
    const proxies = parse(value);
    const http = if (configured(env, "HTTP_PROXY")) null else proxies.http;
    const https = if (configured(env, "HTTPS_PROXY")) null else proxies.https;
    if (http == null and https == null) return;
    if (http) |address| try setProxy(env, allocator, "HTTP_PROXY", address);
    if (https) |address| try setProxy(env, allocator, "HTTPS_PROXY", address);
    if (env.contains("NO_PROXY")) return;
    var exclusions: std.ArrayList(u8) = .empty;
    defer exclusions.deinit(allocator);
    var rules = std.mem.tokenizeAny(u8, bypass, ";, \t\r\n");
    while (rules.next()) |rule| {
        if (std.ascii.eqlIgnoreCase(rule, "<local>")) continue;
        try exclusions.appendSlice(allocator, rule);
        try exclusions.append(allocator, ',');
    }
    try exclusions.appendSlice(allocator, "localhost,127.0.0.1,::1");
    try env.put("NO_PROXY", exclusions.items);
}

const Proxies = struct { http: ?[]const u8 = null, https: ?[]const u8 = null };

fn parse(value: []const u8) Proxies {
    var result: Proxies = .{};
    var shared: ?[]const u8 = null;
    var entries = std.mem.tokenizeAny(u8, value, "; \t\r\n");
    while (entries.next()) |entry| {
        if (std.mem.indexOfScalar(u8, entry, '=')) |index| {
            const scheme = entry[0..index];
            const address = entry[index + 1 ..];
            if (address.len == 0) continue;
            if (std.ascii.eqlIgnoreCase(scheme, "http")) result.http = address;
            if (std.ascii.eqlIgnoreCase(scheme, "https")) result.https = address;
        } else if (shared == null) {
            shared = entry;
        }
    }
    if (result.http == null) result.http = shared;
    if (result.https == null) result.https = shared;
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

test "Windows manual proxy fills only missing schemes and preserves explicit exclusions" {
    const allocator = std.testing.allocator;
    var env = std.process.Environ.Map.init(allocator);
    defer env.deinit();
    try env.put("HTTP_PROXY", "http://explicit:8080");
    try env.put("NO_PROXY", "internal.example");
    try applyManual(allocator, &env, "proxy:8000;https=secure:8080", "<local>;*.example.com");
    try std.testing.expectEqualStrings("http://explicit:8080", env.get("HTTP_PROXY").?);
    try std.testing.expectEqualStrings("http://secure:8080", env.get("HTTPS_PROXY").?);
    try std.testing.expectEqualStrings("internal.example", env.get("NO_PROXY").?);
}
