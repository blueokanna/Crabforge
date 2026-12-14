"use strict";
const byId = (id) => document.getElementById(id);
const zh = navigator.language.toLowerCase().startsWith("zh");
const translations = {
  "Client access": "客户端权限",
  "Gateway key": "网关密钥",
  "View access": "查看权限",
  "Read-only access": "只读访问",
  "Concurrent requests": "并发请求数",
  "Active conversations": "活跃会话数",
  "Extra requests wait in order.": "超出上限的请求按顺序排队。",
  "Conversations expire after 30 minutes of inactivity.":
    "会话空闲 30 分钟后释放名额。",
  "Outgoing requests are masked": "发往上游前脱敏",
  "Enter your key to load current limits, usage and models.":
    "输入网关密钥，查看当前上限、用量和可用模型。",
  Refresh: "刷新",
  "Sign out": "退出",
  "Usage limits": "用量上限",
  "Recorded usage": "已记录用量",
  "Client setup": "客户端配置",
  Model: "模型",
  Client: "客户端",
  "Copy setup": "复制配置",
  Today: "今天",
  "Last 7 days": "最近 7 天",
  "Last 30 days": "最近 30 天",
  "No limits configured": "未设置上限",
  "Usage recording is off": "未启用用量记录",
  "Invalid or disabled key": "密钥无效或已停用",
  "Unable to load access. Try again.": "暂时无法读取权限，请重试。",
  "Selected models": "指定模型",
  "All models": "全部模型",
  "Limit reached": "已达上限",
  Available: "可用",
  "Account window": "账号额度窗口",
  Resets: "重置时间",
  day: "每日",
  week: "每周",
  month: "每月",
  total: "累计",
  "tokens left": "剩余 token",
  reserved: "已预留",
  requests: "次请求",
  input: "输入",
  output: "输出",
  estimated: "估算",
  left: "剩余",
  "models available": "个可用模型",
  Copied: "已复制",
  "Select and copy the text above.": "请选择并复制上方文本。",
  "Set CRABFORGE_GATEWAY_KEY in your environment, then use this Codex configuration.":
    "在环境中设置 CRABFORGE_GATEWAY_KEY，然后使用以下 Codex 配置。",
  "Set CRABFORGE_GATEWAY_KEY in your shell before running these commands.":
    "执行以下命令前，请在终端中设置 CRABFORGE_GATEWAY_KEY。",
};
const t = (text) => (zh ? (translations[text] ?? text) : text);
document.documentElement.lang = zh ? "zh-CN" : "en";
document.title = `Crabforge · ${t("Client access")}`;
document.querySelectorAll("[data-label]").forEach((el) => {
  el.textContent = t(el.dataset.label);
});
byId("address").textContent = location.host;
const number = (value) => (value == null ? "—" : value.toLocaleString());
const money = (value) =>
  value == null
    ? "—"
    : `USD ${value.toLocaleString(undefined, { maximumFractionDigits: 9 })}`;
function append(parent, type, text) {
  const node = document.createElement(type);
  node.textContent = text;
  parent.append(node);
  return node;
}
function budget(limit) {
  const card = append(byId("limits"), "article", "");
  const period = t(
    limit.window === "account" ? "Account window" : limit.window,
  );
  append(
    card,
    "strong",
    `${period} · ${t(limit.scoped ? "Selected models" : "All models")}`,
  );
  const state = append(
    card,
    "b",
    t(limit.spent ? "Limit reached" : "Available"),
  );
  if (limit.spent) state.className = "spent";
  for (const [total, left, reserved, format, label] of [
    [
      limit.tokens,
      limit.leftTokens,
      limit.reservedTokens,
      number,
      "tokens left",
    ],
    [limit.cost, limit.leftCost, limit.reservedCost, money, "left"],
  ]) {
    if (total == null) continue;
    append(card, "p", `${format(left)} / ${format(total)} ${t(label)}`);
    const progress = append(card, "progress", "");
    progress.setAttribute("aria-label", t(label));
    progress.max = total;
    progress.value = left;
    if (reserved > 0) append(card, "p", `${format(reserved)} ${t("reserved")}`);
  }
  if (limit.resetsAt)
    append(
      card,
      "p",
      `${t("Resets")} · ${new Date(limit.resetsAt * 1000).toLocaleString()}`,
    );
}
const quote = (text) => "'" + text.replaceAll("'", "'\\''") + "'";
function configure() {
  const model = byId("models").value;
  const base = location.origin;
  const codex = byId("client").value === "Codex";
  byId("copied").textContent = "";
  byId("instructions").textContent = t(
    codex
      ? "Set CRABFORGE_GATEWAY_KEY in your environment, then use this Codex configuration."
      : "Set CRABFORGE_GATEWAY_KEY in your shell before running these commands.",
  );
  const setups = {
    OpenAI: `export OPENAI_BASE_URL=${quote(base + "/v1")}\nexport OPENAI_API_KEY="$CRABFORGE_GATEWAY_KEY"\nexport OPENAI_MODEL=${quote(model)}`,
    "Claude Code": `export ANTHROPIC_BASE_URL=${quote(base + "/agent/claude")}\nexport ANTHROPIC_AUTH_TOKEN="$CRABFORGE_GATEWAY_KEY"\nexport ANTHROPIC_MODEL=${quote(model)}`,
    Codex: `model_provider = "crabforge"\nmodel = ${JSON.stringify(model)}\n\n[model_providers.crabforge]\nname = "Crabforge"\nbase_url = ${JSON.stringify(base + "/agent/codex/v1")}\nmodel_catalog_url = ${JSON.stringify(base + "/v1/codex/models")}\nwire_api = "responses"\nrequires_openai_auth = false\nsupports_websockets = false\nrequest_max_retries = 0\nstream_max_retries = 0\nenv_key = "CRABFORGE_GATEWAY_KEY"`,
  };
  byId("config").textContent = setups[byId("client").value];
}
function render({
  usage,
  limits,
  models,
  readOnly,
  maxConcurrency,
  maxSessions,
  masking,
}) {
  byId("limits").replaceChildren();
  byId("usage").replaceChildren();
  for (const [cap, label, help] of [
    [maxConcurrency, "Concurrent requests", "Extra requests wait in order."],
    [
      maxSessions,
      "Active conversations",
      "Conversations expire after 30 minutes of inactivity.",
    ],
  ]) {
    if (!cap) continue;
    const card = append(byId("limits"), "article", "");
    append(card, "strong", t(label));
    append(card, "b", number(cap));
    append(card, "p", t(help));
  }
  if (!limits.length && !maxConcurrency && !maxSessions)
    append(byId("limits"), "article", t("No limits configured"));
  limits.forEach(budget);
  if (usage) {
    for (const [key, title] of [
      ["today", "Today"],
      ["week", "Last 7 days"],
      ["month", "Last 30 days"],
    ]) {
      const row = usage[key];
      const card = append(byId("usage"), "article", "");
      append(card, "strong", t(title));
      append(card, "b", `${number(row.requests)} ${t("requests")}`);
      append(
        card,
        "p",
        `${number(row.tokens.input)} ${t("input")} · ${number(row.tokens.output)} ${t("output")}`,
      );
      append(
        card,
        "p",
        `${money(row.tokens.estimated_usd)} ${t("estimated")} (${row.priced}/${row.attempts})`,
      );
    }
  } else append(byId("usage"), "article", t("Usage recording is off"));
  byId("count").textContent = readOnly
    ? t("Read-only access")
    : [
        `${number(models.length)} ${t("models available")}`,
        masking && t("Outgoing requests are masked"),
      ]
        .filter(Boolean)
        .join(" · ");
  const selected = byId("models").value;
  const options = document.createDocumentFragment();
  models.forEach((id) => append(options, "option", id));
  byId("models").replaceChildren(options);
  if (models.includes(selected)) byId("models").value = selected;
  byId("setup").hidden = !models.length;
  if (models.length) configure();
  else
    for (const id of ["config", "instructions", "copied"])
      byId(id).replaceChildren();
  byId("details").hidden = false;
  byId("login").hidden = true;
}
let credential = "";
let active;
function clear() {
  active?.abort();
  active = undefined;
  credential = "";
  for (const id of [
    "usage",
    "limits",
    "models",
    "config",
    "instructions",
    "notice",
    "count",
    "copied",
  ])
    byId(id).replaceChildren();
  byId("secret").value = "";
  byId("login").hidden = false;
  byId("details").hidden = true;
  byId("submit").disabled = byId("refresh").disabled = false;
}
async function load() {
  const request = (active = new AbortController());
  byId("submit").disabled = byId("refresh").disabled = true;
  byId("notice").textContent = "";
  try {
    const response = await fetch("/v1/crabforge/me", {
      headers: { Authorization: `Bearer ${credential}` },
      credentials: "omit",
      signal: request.signal,
      cache: "no-store",
      redirect: "error",
    });
    if (!response.ok) throw new Error(String(response.status));
    const data = await response.json();
    if (active === request) render(data);
  } catch (error) {
    if (active !== request) return;
    clear();
    byId("notice").textContent = t(
      error.message === "401"
        ? "Invalid or disabled key"
        : "Unable to load access. Try again.",
    );
  } finally {
    if (active === request)
      byId("submit").disabled = byId("refresh").disabled = false;
  }
}
byId("login").addEventListener("submit", (event) => {
  event.preventDefault();
  credential = byId("secret").value;
  byId("secret").value = "";
  load();
});
byId("models").onchange = byId("client").onchange = configure;
byId("clear").onclick = clear;
byId("refresh").onclick = load;
window.addEventListener("pagehide", clear);
byId("copy").onclick = async () => {
  try {
    await navigator.clipboard.writeText(byId("config").textContent);
    byId("copied").textContent = t("Copied");
  } catch {
    const range = document.createRange();
    range.selectNodeContents(byId("config"));
    getSelection().removeAllRanges();
    getSelection().addRange(range);
    byId("copied").textContent = t("Select and copy the text above.");
  }
};
