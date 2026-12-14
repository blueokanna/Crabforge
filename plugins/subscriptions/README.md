# Native subscription adapters

Build from the repository root with Zig 0.17.1. Each program implements [executable protocol v1](../../docs/subscription-plugins.md#executable-protocol-v1). Registry IDs are the slugs below.

```powershell
zig fmt --check plugins\subscriptions
zig test plugins\subscriptions\tests.zig
foreach ($slug in 'workbuddy','zcode','qoder','trae','kiro','opencode-zen-free') {
    zig build-exe -O ReleaseSafe -target x86_64-windows "-femit-bin=crabforge-$slug.exe" "plugins\subscriptions\$slug.zig"
    if ($LASTEXITCODE) { throw "Failed to build $slug" }
}
```

The CLI adapters require `requires_runtime: true`, `text_prompt: true` and `command: [adapter, absolute_native_cli_path]`. For existing CLI logins include `HOME` on Unix or `USERPROFILE`, `APPDATA` and `LOCALAPPDATA` on Windows in the account's `env` list. Without this opt-in the adapter supplies an account-local home. Use one profile per identity. `login` connects only after checking the official CLI. Keep a shared CLI login under the control of its owner.

| Slug | Official runtime | Account settings |
| --- | --- | --- |
| `workbuddy` | [WorkBuddy Code](https://www.codebuddy.ai/docs/cli/acp) `codebuddy --acp` | Existing CLI login or `CODEBUDDY_API_KEY` and edition-specific `CODEBUDDY_INTERNET_ENVIRONMENT` |
| `qoder` | [Qoder CLI](https://docs.qoder.com/cli/acp) `qoder --acp` | `qoder login` or `QODER_PERSONAL_ACCESS_TOKEN` |
| `trae` | [TraeCode CLI](https://docs.trae.cn/cli_agent-client-protocol) `traecli acp serve` | [CLI login](https://docs.trae.cn/cli_get-started-with-trae-cli-2) or `TRAECLI_PERSONAL_ACCESS_TOKEN` during login |
| `kiro` | [Kiro CLI](https://kiro.dev/docs/cli/v3/acp-migration/) `kiro-cli acp --agent-engine=v3 --workspace-trust=untrusted` | Kiro CLI 3.9+ with `kiro-cli login` |
| `opencode-zen-free` | [OpenCode](https://opencode.ai/docs/cli/acp/) `opencode acp` | Only [public zero-price chat models](https://opencode.ai/docs/console/api/models/) also available in the CLI |
| `zcode` | Native HTTPS, `requires_runtime: false`, `text_prompt: false`, `command: [adapter]` | `ZCODE_MODEL` and exactly one **standard** `ZAI_API_KEY` or `ZHIPU_API_KEY` |

## Authentication and usage

The host appends `login`, `logout`, `inspect` or `complete` to the configured command and sets `CRABFORGE_SUBSCRIPTION_DIRECTORY` to an absolute path. Pass just the names of the required environment variables in account configuration. Keep secret values out of arguments, registry files and source control. Use a native binary on Windows, including when an npm installation also supplies a `.cmd` launcher.

- WorkBuddy Code uses the international service by default. Set `CODEBUDDY_INTERNET_ENVIRONMENT` to `internal` for China or `ioa` for iOA.
- Qoder and Trae can run the official login command on an explicit `login` after an ACP authentication challenge. Trae's PAT goes only to `traecli login --with-trae-pat`. Complete terminal-only prompts and any first-run setup in the official CLI, then opt in to that profile.
- Kiro uses CLI-managed authentication. Its [V3 extension](https://kiro.dev/docs/cli/v3/acp-migration/) is queried only if the server advertises `_kiro/account/getUsage` and the host did not request a catalog-only inspection. A single unambiguous credit entry with numeric usage and limit can yield a remaining percentage. Other formats, bonus balances and active trials leave quotas unknown. Context usage is never treated as account credit.
- [Zen free chat](https://opencode.ai/docs/console/models/) runs through the official OpenCode CLI. Use OpenCode 2.x. Each inspection, connection and completion requires an exact match between the current `opencode/<id>` selector and the public Zen chat catalog. Text input, output and any advertised cache rates must be zero. No paid fallback is selected. OpenCode may allow anonymous access. Connection indicates that the CLI can list eligible models and does not establish a paid plan. Sign in with `opencode auth login` if required.
- [ZCode](https://zcode.z.ai/en/docs/configuration) desktop sign-in and [Z.ai](https://docs.z.ai/devpack/tool/others) or [BigModel](https://docs.bigmodel.cn/cn/coding-plan/overview) Coding Plan entitlements stay with approved products. Use a **standard API key only**. Standard API calls can incur charges. The key name selects `api.z.ai` or `open.bigmodel.cn` respectively. `login` and `inspect` submit a fixed `Hello` example to the [tokenizer](https://docs.z.ai/api-reference/tools/tokenizer) with `ZCODE_MODEL`. Only that configured ID is listed on success. Tokenization does not guarantee inference permission. `complete` uses the same issuer's [Chat Completions API](https://docs.z.ai/guides/develop/http/introduction). No fallback to a different issuer or billing endpoint occurs.

`logout` disconnects this account locally until a successful `login`. It leaves CLI credentials and API keys intact. Revoke credentials with the issuer or the official CLI. Unknown quotas are returned as an empty array. A catalog response establishes model discovery only. The provider may still reject a prompt for access, rate or balance reasons.

## Runtime boundaries

Each CLI invocation uses a fresh ACP session in the account's `workspace` directory. Model selection follows the CLI's advertised config options or legacy selector. Only assistant text is forwarded. The adapter advertises no filesystem or terminal access, cancels permission requests and never accepts an automatic approval mode. It restricts tools through the [WorkBuddy](https://www.codebuddy.ai/docs/cli/cli-reference) and [Qoder](https://docs.qoder.com/cli/cli-reference) flags, selects Trae's default permission mode, sets Kiro's untrusted workspace mode and writes a [deny rule](https://opencode.ai/docs/config/) to the dedicated OpenCode workspace. CLI defaults, extensions, credentials, managed settings and local transcript storage remain under the CLI's control. Use a dedicated OS account or sandbox when handling untrusted requests.

The Zig tests run offline with synthetic protocol frames. After staging the executables, run `cargo test --locked -p crabforge-core --test subscription_pool -- --zig-subscriptions-check <plugin-directory>` with the path to that directory. This check starts the packaged WorkBuddy, Qoder, Trae and Kiro binaries against a local ACP fixture. It exercises account isolation, model selection, streaming, sign-out and reconnection without a vendor account. Live access and available credit still depend on the official service.
