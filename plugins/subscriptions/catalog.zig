const std = @import("std");
const p = @import("protocol.zig");
const Value = p.Value;
const get = p.get;
const text = p.text;
const eq = p.eq;

pub const Catalog = struct {
    models: std.ArrayList([]const u8) = .empty,
    labels: Value = .{ .object = .{} },
    rates: Value = .{ .object = .{} },
    current: []const u8 = "",
    config: ?[]const u8 = null,

    pub fn has(self: Catalog, id: []const u8) bool {
        for (self.models.items) |candidate| if (eq(id, candidate)) return true;
        return false;
    }

    pub fn read(a: p.Allocator, session: Value, zen: ?Value) !Catalog {
        var result: Catalog = .{};
        var free: std.StringHashMapUnmanaged(void) = .empty;
        if (zen) |response| {
            const entries = get(response, "data");
            if (entries != .array) return error.InvalidResponse;
            var seen: std.StringHashMapUnmanaged(void) = .empty;
            for (entries.array.items) |model| {
                const id = text(get(model, "id"));
                if (!p.validModel(id) or std.mem.findScalar(u8, id, '/') != null) continue;
                if ((try seen.getOrPut(a, id)).found_existing) return error.InvalidResponse;
                if (@import("api.zig").isFree(model)) try free.put(a, try std.mem.concat(a, u8, &.{ "opencode/", id }), {});
            }
        }
        const selector = modelOption(session);
        if (selector != .null) {
            const config_id = text(get(selector, "id"));
            if (config_id.len == 0 or config_id.len > 256) return error.InvalidResponse;
            result.config = config_id;
            result.current = text(get(selector, "currentValue"));
        } else result.current = text(get(get(session, "models"), "currentModelId"));
        const options = if (selector == .null) get(get(session, "models"), "availableModels") else get(selector, "options");
        for (p.items(options)) |option| {
            const group = get(option, "options");
            for (if (group == .array) group.array.items else &[_]Value{option}) |model| {
                const id = text(get(model, if (selector == .null) "modelId" else "value"));
                if (!p.validModel(id) or (zen != null and !free.contains(id)) or result.has(id)) continue;
                if (result.models.items.len >= 512) return error.CatalogTooLarge;
                try result.models.append(a, id);
                const label = text(get(model, "name"));
                if (label.len != 0 and label.len <= 512) try result.labels.object.put(a, id, .{ .string = label });
                if (zen != null) {
                    var rate = Value{ .object = .{} };
                    try rate.object.put(a, "rate", .{ .integer = 0 });
                    try result.rates.object.put(a, id, rate);
                }
            }
        }
        if (result.models.items.len == 0) return error.NoCatalog;
        return result;
    }
};

pub fn modelOption(session: Value) Value {
    for (p.items(get(session, "configOptions"))) |option| {
        if (eq(text(get(option, "type")), "select") and
            (eq(text(get(option, "category")), "model") or eq(text(get(option, "id")), "model"))) return option;
    }
    return .null;
}
