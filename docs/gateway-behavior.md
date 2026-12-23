# Gateway behavior

[Setup](../README.md) · [简体中文](../README.zh-CN.md) · [Subscription plugin protocol](subscription-plugins.md)

## Routing templates

**Route groups → Routing templates** previews the current catalog. The CLI provides the same previews as JSON with `crabforge-cli group templates`. An unavailable choice includes `need` and `why`. Create a group with `crabforge-cli group template <kind> [name...]`. The name is a display label. Use the returned `group/` address for inference. Duplicate IDs and labels receive independent numeric suffixes.

| Kind | Initial group ID | Generated behavior |
| --- | --- | --- |
| `smart` | `smart-split` | Put the strongest model first for complex tasks and the lower-cost model first for routine tasks. Conversation compaction selects the lower-cost model. An image selects the strongest when only it accepts images. These explicit rules skip classification. |
| `thrifty` | `cheap-first` | Try up to two lower-cost models from different providers, then the strongest. Prefer the strongest at `high` effort or above. Apply the same image rule as `smart`. |
| `steady` | `never-stuck` | Try the strongest model from each of up to three providers in descending rank order. |
| `plan` | `plan-first` | Choose up to three providers, placing subscriptions and recognized token plans first. Requires at least one plan. |
| `fast` | `fastest-first` | Select the same candidates as `steady` and order them with `--quota fast`. |
| `even` | `spread-evenly` | Rotate among up to four providers offering the strongest model. Compare the final path component of each model ID case-insensitively. A single provider can start the group. |

`steady`, `plan` and `fast` require at least two eligible providers. `smart` and `thrifty` require a lower-cost candidate. The `smart` template needs a classifier and prefers a Decisions endpoint. Otherwise it looks for an inexpensive non-reasoning model and can use the lower-cost member itself. Classifier requests can incur usage. The `smart` quota strategy below orders members by allowance.

Selection considers enabled, listed chat models. It uses the manufacturer's output tariff when known, then the provider's base rate with its permanent multiplier. Temporary rate windows have no effect. Models above USD 100 per million output tokens are excluded. The ranking favors a known manufacturer tariff, a rate of at least USD 10, larger model classes, recent releases and higher output rates, in that order. Ties preserve configuration order. A lower-cost candidate with a positive known rate must cost at most a quarter as much or belong to a smaller class and cost less. When either rate is zero or unknown, the smaller class determines eligibility.

`group_templates` stores the template kind and a SHA-256 digest of the last generated routing fields. Catalog changes refresh the selection while that digest matches. Changing members, their enabled state, the strategy, rules or classifier ends automatic refresh. Renames, notes and context preferences retain it. Copies and shared definitions carry the selected routes independently. When a template cannot be regenerated, a disabled or delisted member stays configured. Permanently removed members and obsolete rules are dropped. If no configured member survives, replace or remove the group before deleting its last provider.

## Ranking

`group/name` resolves to a configured member list. Manual picks restrict that list. Pause rules exclude members, and matching preference rules place their targets ahead of the rest. The gateway filters the remaining branches by protocol, model availability, fallback restrictions and active API cooldowns. A nested group contributes its best eligible rank to the parent. Its own ordering applies when dispatch reaches it. Repeated references to a model result in at most one attempt per round.

`group set` accepts one ordering strategy. Without one, dispatch follows list order. `--rotate`, `--weight` and `--pick` select round robin, weighted round robin and manual selection. `--quota` stores one of the following names in `group_quota`, keyed by the group ID without `group/`. Ties preserve member order.

| Name | Ordering and missing data |
| --- | --- |
| `smart` | Prefer known allowances above 10% remaining. Compare the UTC hour of the weekly reset if available, then the earliest applicable reset hour and the remaining percentage. Unknown quotas follow healthy known quotas. At 90%, 98% and 100% used, candidates move into progressively lower priority bands. |
| `usage` | Prefer the largest remaining percentage across candidates. An unknown allowance counts as 100% remaining. Less recent token traffic wins ties. |
| `pace` | Divide the remaining weekly percentage by hours to reset, using at least one hour. Shorter windows from one hour to under one day can lower the result. Without a weekly window, use the tightest short rate, then a dated balance, then the remaining percentage divided by 168. Rates within 10% of the highest healthy rate compete on recent traffic. |
| `drain` | Start in list order. Keep the successful member and account until failure, exhaustion or loss of eligibility. Continue from the current position when a reading confirms exhaustion. |
| `pace-drain` | Choose by `pace`, then keep the selected member and plugin account while eligible. Failure, credit refusal, exhaustion or loss of eligibility permits reselection. A healthier later reading on another member alone leaves the selection in place. |
| `cheap` | Compare input plus output USD rates per million tokens, then cache read rates. An explicit model price takes precedence over the catalog's `free_models` flag. Unknown prices follow all known prices. |
| `free` | Try zero-cost models in list order, then the remaining models in list order. Account plan names and temporary discounts do not change this classification. |
| `expiring` | Prefer free plans and zero-cost models. Compare the earliest reset or credit expiry by UTC hour, with unknown dates last. Rank paid candidates by `smart`. Move candidates with at most 2% remaining behind both sets. |
| `free-cheap` | Use the same free and depleted sets as `expiring`. Compare paid candidates by current price as for `cheap`, then by earliest expiry hour. |
| `small` | Prefer non-depleted members with room, then avoid low balances and select the smallest known context. Unknown sizes follow comparable known fits. An undersized member can still be tried as a fallback. |
| `fast` | Compare recent estimates of first-token latency plus the time to generate 200 tokens. Speeds within 10% of the best estimate preserve list order. With no samples, rotate through unmeasured members. With samples, probe one unmeasured member every fifth selection, beginning with the first eligible probe. |

The gateway estimates input by dividing the UTF-8 byte length of recognized instructions, message text and tool data by four. It counts tool declarations, function namespaces and arguments, including structured `tool_use.input` in Messages. A text result counts equally as a string, as `input_text` blocks in Responses or as `text` blocks inside a Messages `tool_result`. An image in a tool result activates image routing rules.

At 95% of a known member window, a larger eligible member takes priority across nested groups. If all known fits are near capacity, the largest fit takes priority. Members with unknown sizes retain their eligibility. Smaller members remain available for fallback. A manual pick or established strict binding constrains this choice. Tokenizers, images, tool overhead and generation budgets can change the actual fit.

An explicit subscription plugin strategy controls its own accounts. Otherwise `smart`, `usage`, `pace`, `drain`, `pace-drain`, `expiring` and `fast` also choose among the plugin's accounts. `small` uses `smart` and `free-cheap` uses `expiring` within one model. `free` and `cheap` leave account ordering to the plugin. See [account policies](subscription-plugins.md#account-policies) for binding, exclusions and caps.

`drain` and `pace-drain` share a cache of up to 1,024 choices scoped to the caller’s access policy and canonical group or direct model. A replacement API key or plugin authorization has a distinct identity. Explicit account pins bypass the retained choice. A nested group with its own strategy keeps it. Direct calls to the subgroup maintain their own selections. Cancelling a healthy request leaves the selection intact.

### Quota inputs

`crabforge-cli quota` returns one JSON array covering supported provider usage endpoints and registered subscription pools. A failed lookup contributes an error to its own entry. `provider usage <id>` reads one supported provider. `subscription-plugin accounts <id>` queries one plugin. These commands can contact the provider or start its local adapter.

For each candidate, the lowest active remaining percentage controls its allowance. Expired readings, balances without a percentage and separate nonblocking windows do not establish a percentage. An explicit unavailable API balance counts as depleted. A rank affects selection order. The account pool enforces known caps before submission.

`pace` calculates a separate hourly rate for expiring credits when a subscription adapter reports their expiry. Credits valid past the plan reset are removed from the expiring share at that reset. If the adapter omits the expiring amount, the calculation uses the full remaining allowance. Windows shorter than an hour can still affect eligibility and the remaining percentage, while their hourly rate is excluded. [Quota fields](subscription-plugins.md#executable-protocol-v1)

Group ranking reads up to four providers at a time with a twelve-second overall budget. A supported provider lookup has a four-second timeout. Successful readings are cached for up to sixty seconds or the earliest future reset. Failed lookups use a fifteen-second cache. Native account inspections have a separate process-wide concurrency limit of four. Ranking and inference share account readings.

To compare a weekly limit with a shorter one, `pace` first uses reported capacities in matching units. Next it uses estimated API costs per percentage point consumed, then token counts when costs are unavailable. The ratio must be between one and the number of short windows in a week. The fallback assumes seven five-hour allowances per week, scaled to the actual duration.

Measurement starts at an observed 100% reading with a known end time. Each authorization tracks at most 32 counters by duration, end time and optional model. The gateway records each attempt before submission. Pending attempts suspend the estimate. An explicit rejection releases the pending count. Missing usage or an interrupted submission invalidates the affected counters. A response started before a new observation cannot add usage to the new period. Activity outside the gateway and delayed provider readings can affect these estimates.

Recent traffic uses a one-hour half-life. A measured attempt starts at one unit and adds the reported input and output count less that initial unit, with a floor of zero for the increment. Speed estimates have a twenty-minute half-life and expire after one hour of inactivity. A sample requires a recognized streaming output, at least two reported output tokens, at least one millisecond of generation time and a successful protocol terminator. `fast` uses ordinary requests for exploration. It issues no extra inference requests.

## Local routing plugins

Install a self-contained JavaScript or WebAssembly module on each gateway that needs it. Installation validates its exports, stores a local copy and enables the module. Reinstall the same ID to replace it. The optional options file must contain a JSON object of at most 64 KiB.

```sh
crabforge-cli routing-plugin install local ./routes.mjs --options ./options.json
crabforge-cli routing-plugin list
crabforge-cli group set review primary/model secondary/model --quota local/Pick
crabforge-cli gateway-key routing <id> local/Pick
crabforge-cli subscription-plugin configure copilot-subscription work --routing local/Pick
crabforge-cli routing-plugin off local
crabforge-cli routing-plugin on local
crabforge-cli routing-plugin remove local
```

JavaScript modules export `strategies`, `onUsage`, or both as named exports or properties of a default object. A strategy entry can be a function or an object with an `order` method. Module IDs and strategy names accept up to 128 ASCII letters, digits, dots, underscores or hyphens. Strategy names start with a letter or digit. Case matters. The local `routing-plugins.json` registry holds up to eight modules and 1 MiB in total. Shared group definitions retain only `module/strategy`.

`order(pool, seats, options)` returns a zero-based permutation containing each seat exactly once. For a group, `pool` is `group/<id>` and each seat describes the first eligible route in one branch. For a subscription policy, `pool` is the provider ID and seats describe eligible accounts. The gateway keeps control of grants, account pins, session bindings, cooldowns, context fit and fallback. A missing or disabled strategy, invalid order, exception, full queue or timeout preserves the input order.

| Seat field | Meaning |
| --- | --- |
| `key`, `account` | Route identifier and subscription flag. Account pools use `provider@account`. Model routes use `provider/original-model`. |
| `known`, `used`, `learns` | Whether the allowance is known, percentage used and whether an unmeasured account can learn its allowance from a request. Check `known` before using `used`. |
| `soon`, `pace` | Renewal times in Unix milliseconds, longest window first, and estimated allowance available per hour. |
| `weight`, `tokens`, `resting` | Current or saved weight, recent traffic with an hourly half-life and the model's cooldown flag. A strategy must include resting seats in its permutation. The gateway skips them until the cooldown expires. |

`soon` uses the applicable renewal times. Credits that expire before reset contribute their earlier expiry. If the entire remaining balance survives a reset, its expiry determines the date. A window with a known duration and no future reset uses the current time plus its duration. Authorization revisions distinguish successive logins in the ordering cache and stay private to the gateway.

`onUsage(row, options)` receives completed upstream attempts even when `usage_history` is off. Rows include Unix time in milliseconds, operation, agent, provider, requested and routed model IDs, available account and key IDs, token counts, elapsed time, first-token latency, HTTP status, attempt number and estimated USD cost (`null` if unknown). An upstream model ID and error category can also be present. Prompts, replies, credentials, session IDs, request IDs and error text are excluded. An observer can run without exporting a strategy.

Both JavaScript hooks can return promises. They share one serialized runtime per active module. Each invocation gets fresh inputs. The runtime has an 8 MiB JavaScript memory limit and a 256 KiB stack limit. It provides no module loader, environment access, filesystem or network bindings. Ordering has a five-second deadline and a 16-entry queue. Usage delivery is asynchronous with a one-second execution deadline and a separate 1,024-row queue. Orders have priority. A full usage queue drops incoming rows. Replacing or disabling a module retires its state. Interrupted runtimes restart on the next call.

### WebAssembly routing ABI

Install a binary module with `crabforge-cli routing-plugin install local ./routes.wasm --options ./options.json`. Compile Zig, Rust, C or C++ for freestanding WebAssembly and export the ABI symbols. Use `local/<name>` wherever a routing strategy can be selected. Wasmi runs the module in-process without an external runtime or WASI imports.

| Export | Signature and behavior |
| --- | --- |
| `memory` | One linear memory containing the input and output buffers. |
| `crabforge_abi_version` | `() -> i32`. Returns `1`. |
| `crabforge_alloc` | `(size: i32) -> i32`. Returns the byte offset of a writable region of at least `size` bytes. A negative offset fails the call. |
| `crabforge_order_<name>` | `(input_ptr: i32, input_len: i32, output_ptr: i32, output_capacity: i32) -> i32`. Writes the result and returns its byte length. A zero or negative length fails the call. |

The host calls `crabforge_alloc` once with the combined size of the input and output buffers. It writes UTF-8 JSON with `pool`, `seats` and `options` fields at `input_ptr` and places the output buffer directly after those bytes. Read exactly `input_len` bytes. Write a JSON array with the complete zero-based permutation to `output_ptr`, within `output_capacity`. Neither buffer requires a terminator. Strategy names follow the same rules as JavaScript exports.

The worker compiles the module on first use and starts a fresh instance for every decision. The module limit is 512 KiB within the registry’s 1 MiB total. Each decision has limits of 8 MiB of linear memory, 4,096 table elements, four million fuel units, 256 KiB of input and 16 KiB of output. The host grants no filesystem, network or environment access. Traps, invalid results, expired requests and full queues preserve the gateway’s candidate order. Usage observation is available through the JavaScript `onUsage` hook.

## Group affinity

`group set <name> ... --stays <mode>` sets `group_affinity[name]`. Shared groups carry the value in `stays`. The setting applies to the group the client addresses, including its aliases. A nested group contributes its actual answering model. Without a group setting or a session identifier, the gateway uses the provider's normal selection policy. An existing setting survives `group set` when `--stays` is omitted.

| Mode | Selection across requests |
| --- | --- |
| `off` | Apply the configured routing policy each time. |
| `turn` | Prefer the previous model and plugin account when a tool result continues the same user turn. |
| `auto` | Apply `turn` and prefer a successful response for five minutes if it reported at least 1,024 cache tokens, or at least 1,024 input tokens with no cache activity. |
| `session` | Prefer the previous successful selection. Allow another eligible member to answer if necessary. |
| `strict` | Restrict subsequent requests to the bound model and plugin identity. A competing selection for that session returns HTTP 503. |

Bindings use the canonical group ID, client identity and session ID. The in-memory table holds up to 1,024 entries and expires them after 30 minutes without a successful response. Manual picks, pause rules, protocol compatibility, model exclusions and cooldowns constrain the eligible set. A strict plugin policy remains in force when a group requests a weaker policy. A disabled, reauthorized or capped plugin account cannot serve an existing strict binding. A fresh session can select a different account.

The gateway publishes a binding only after the response completes successfully. A failed or cancelled turn releases a strict reservation. If concurrent responses finish out of order, the older attempt cannot overwrite a newer successful binding.

## Catalog IDs and API selection

Native client menus, saved profiles and `/agent/CLIENT/v1/models` list conversational routes. The shared `/v1/models` directory also includes authorized media, embedding and other specialized routes. A mixed group derives its conversation limits, image support and reasoning levels from its conversational members. Saved selections follow provider, model and group renames. Exact IDs take precedence over historical names.

Use **Model settings** or `model id` to change a model's name in client catalogs. Quote names containing spaces. The provider's `model_ids` maps each local ID to the original vendor ID. An occupied ID cannot be reassigned to another model. If a later directory lists a vendor model with the same ID as a local mapping, the mapping takes precedence.

```sh
crabforge-cli model id relay/vendor-model daily
crabforge-cli model ids
crabforge-cli model apis relay
crabforge-cli model api relay/daily responses
crabforge-cli model api relay/daily --reset
crabforge-cli model id relay/daily --reset
```

Renaming updates group references, limits and model settings. Earlier IDs remain resolvable for grants, budgets and saved profiles. The gateway uses the original ID for manufacturer metadata, model families, subscription requests and provider quota observations. A relay can require a separate [submission name](#upstream-names-and-plan-credits).

`models relay --sync` replaces the selected HTTP models and their directory snapshot after complete discovery. It keeps ID mappings, API preferences and wildcard submission rules. It removes exact submission overrides for models that leave the selection. Resetting a retained ID mapping leaves a removed model unselected.

`model api` accepts one or more qualified models followed by `chat`, `responses`, `anthropic`, `gemini`, `decide` or `auto`. A batch is saved only if all changes are valid. An explicit `model_apis` entry takes precedence over directory hints. `auto` and `--reset` restore discovery. A conversation API choice requires at least two configured conversation endpoints. Compatible incoming protocols pass through directly. Other conversation requests are translated to the selected API.

With `gemini` selected, translated requests use `streamGenerateContent?alt=sse` even when the client asks for JSON. The gateway assembles text and tool calls from a single candidate, skips hidden thoughts and requires a finish reason or an explicit prompt block. It combines cumulative usage across events and counts reported reasoning tokens once. Translated event streams allow 16 MiB of wire input, including comments. Buffered replies have a 2 MiB content budget. A malformed, incomplete or oversized JSON-bound stream can fall back before publication. The failed attempt retains its reported usage.

`decide` requires a System One endpoint alongside a conversation endpoint on an eligible HTTP provider. Google AI Studio and Ark can supply an inferred decision endpoint. Decision-only models can serve classifiers. Conversational catalogs omit them and groups composed entirely of them. In a mixed group, conversation members determine client context limits and protocol preferences.

### Web search in translated conversations

Clients can request hosted search with Chat `web_search_options`, Responses `web_search` or `web_search_preview`, the Messages web search tool, or Gemini `googleSearch`. By default the gateway checks the original model ID and the [destination service](#web-search-over-mcp) for each attempt. Search runs on that upstream and requires no MCP server. A client function named `web_search` remains a client function.

The local owner's ChatGPT subscription uses the official Codex App Server. `thread/start.config.web_search` defaults to `disabled`. A hosted tool enables `live` search, while `external_web_access: false` selects `cached`. Supported options include up to 100 allowed domain names, `search_context_size` and approximate location. The gateway rejects forced searches, blocked domains and per-turn `max_uses` limits before sending the turn. Thread reuse requires matching search settings and conversation history. Standalone [Codex web.run](#codex-webrun) uses a separate endpoint.

Enable **Use gateway search in conversations** under **Network settings** or run `crabforge-cli mcp-router --search-all on` to use the gateway's search plan. The caller needs access to the conversation model and an eligible search backend. Keys with restricted tools need `crabforge:web-search/web_search`. The switch also applies to [Codex web.run](#codex-webrun). It defaults to off.

For an eligible live request, the gateway gives the conversation model a private search function. The search service receives the model's query and applicable search options. The gateway filters the results and sends them back to the model that requested them, even when a group selected that model. A batch containing client functions returns those calls to the client and skips the private searches. Pinned accounts, offline-only search, provider-specific location settings and requests tied to stored conversations retain their original routing.

One conversation request allows up to six search rounds and 16 calls within 300 seconds. A lower `max_uses` applies first. Model output and search results each have a 2 MiB aggregate limit. Each exchange uses its own admission and budget checks. A change to the active plan, relevant manual selection or access rights can interrupt the reply. The gateway does not retry a failed managed search through the original provider's hosted tool.

Responses and Messages can exchange allowed-domain lists and a forced search choice. A destination that cannot enforce a domain restriction, an offline-only search or a required search is skipped before submission. If no compatible destination remains, the gateway returns HTTP 400. Search context size is a hint on protocols that support it.

Translated JSON and streaming answers append cited HTTP(S) links as numbered endnotes. The gateway retains up to 32 unique links totaling 64 KiB, with an 8 KiB limit per URL. Search arguments, encrypted result blocks and hidden thoughts stay out of the answer. Search progress alone does not start the client reply. A failed or stalled search can fall back until the first visible text or client tool call is published.

Responses clients can request `"include":["web_search_call.action.sources"]`. When the upstream supplies usable URLs, the translated `web_search_call` lists them under `action.sources`. Uncited results stay out of the endnotes. On the next turn, translation skips completed search items and rejects unfinished ones.

On the official Kimi Code and DeepSeek Messages endpoints, the gateway moves deferred Claude Code tool definitions into `tools` once per name. Existing declarations take precedence. Definitions inside tool results become references. DeepSeek also omits replayed client calls with reserved `srvtoolu_` IDs and their paired results. Native server blocks and `advisor` calls are retained. This compatibility handling applies even when page reading is off.

Other compatible Messages relays receive deferred blocks on the first request. If an HTTP 400 or 422 explicitly rejects a deferred block type, the gateway retries once with the definitions in `tools`. Each submission counts against the provider's RPM limit. A successful retry enables this conversion for the provider until the catalog reloads.

### DeepSeek Flash page reading

Set `native_fetch` on the provider or run `crabforge-cli provider set work native-fetch=yes` for provider `work`. Use `native-fetch=no` to restore the default. Both the original model ID and the submitted name must be `deepseek-flash` or start with `deepseek-v4.1-flash`. The destination must be `https://api.deepseek.com/anthropic/v1/messages`. The option applies to client conversations with automatic tool choice and a single unrestricted web search declaration. Internal MCP and classifier calls are excluded.

* With thinking enabled and no client functions, DeepSeek receives `deepseek_web_search` and `deepseek_read_url`. An HTTP 400 explicitly rejecting these tools permits one retry with the original search declaration. A successful retry disables the substitution for that provider and model in the current catalog.
* With thinking off or client functions present, the gateway keeps the search tool and can supply `web_fetch` through DeepSeek's Fetch API. Client tools named `WebFetch`, `web_fetch`, `fetch_url` or `read_url` take precedence. If the model requests both a client function and the managed reader together, the gateway returns the client calls without reading any pages.

The managed reader sends public HTTP(S) URLs to DeepSeek using the same provider key. It checks resolved addresses before submission. Each read has a 30-second deadline and a 2 MiB response limit. The default window is 20,000 characters, with a maximum of 100,000. Failed reads return a tool error. The gateway allows up to six rounds of reads and twelve calls per turn. Each submitted HTTP request counts toward RPM. The turn holds one concurrency slot and rechecks access and budgets before each follow-up.

### Reasoning levels on HTTP relays

Discovery groups compatible IDs such as `nova-4-low` and `nova-4-High` under `nova-4`. The last component of the base ID must contain a digit. At least two distinct suffixes are required from `minimal`, `low`, `medium`, `high` and `xhigh`, matched case-insensitively. Ambiguous levels, conflicting local names, incompatible APIs and non-conversational models stay separate. Preset vendor hosts, remote gateways, Azure, Bedrock and Vertex use their own catalogs.

`model_variants` preserves the upstream spelling for each level. The gateway reads the incoming effort before protocol translation and applies any matching routing rule for the current attempt. It fits the nearest available level, preferring the higher one on a tie. Without an effort, it uses the bare ID when available or fits `medium`. A provider-wide submission template expands against the chosen variant. An exact override for a family expands against its local ID.

The picker, automatic groups, patterns and templates use the family. An existing profile or group can still request a specific member. A grant or budget for a member remains separate from the family. If a refresh splits a family, selected members still present in the directory remain usable. A catalog edit that changes the submitted ID for any level invalidates queued selections.

## Model and group service tiers

```sh
crabforge-cli model tier relay/daily fast
crabforge-cli model tier relay/daily ultrafast --agent codex
crabforge-cli model tier relay/daily --agent codex --reset
crabforge-cli group tier review ultrafast
crabforge-cli group tier review usual --member relay/daily
crabforge-cli group tier review --reset --member relay/daily
```

The gateway first applies the [key policy](#per-key-model-and-routing-settings) to the requested OpenAI tier. For a direct request, an entry in `agent_tiers` takes precedence over `model_tiers`. `usual` clears a direct preference. A direct preference applies only to the requested model. Each fallback starts with the original request.

`group_tiers` stores a group `speed` and optional `members` map. Each direct member inherits the group speed. An explicit `null` for a member follows the request after key policy. Resetting the member removes its entry. Nested groups use their own settings. Group sharing encodes these choices as `speed`, `fast`, `ultra` and `standard`.

Fast selects `priority` and preserves a supported `ultrafast` request. A group requesting Ultrafast uses Fast where that is the highest available tier. An eligible Anthropic Messages request uses `speed` set to `fast` and includes `fast-mode-2026-02-01` in `anthropic-beta`. `/v1/models` and Codex catalogs reflect the selected API, reachable protocols and advertised offers. An Ultrafast-only offer omits Fast and its legacy `additional_speed_tiers` entry. A Priority request never upgrades to Ultrafast. A temporary loss of capability leaves the saved preference intact.

`model fast-offered relay/daily on` advertises priority on a compatible Chat or Responses relay that omits it from the directory. The provider stores the ID in `fast_offered`. `off` restores capability detection. Neither operation changes the saved speed. If the upstream explicitly rejects the top-level `service_tier` on a priority or Ultrafast submission with HTTP 400 or 422, the gateway can retry once without that field. The retry uses the same credential and concurrency slot and consumes another RPM allowance. A successful retry suppresses the field for that provider and API until the gateway configuration is reloaded. The attempt records the tier of the final submission.

Encrypted imports recognize `modelIDs`, `modelAPIs`, `modelFastOffered`, `modelTiers`, `fastPicks` and `ultraPicks` in `settings`. The import report lists skipped entries for unavailable models or unsupported choices.

## Desktop CLI discovery

Desktop detection and `crabforge-cli agent` share a launcher. Automatic discovery checks the version of Antigravity CLI, Claude Code, GitHub Copilot CLI and OpenCode. It skips known editor launchers and the VS Code Copilot installation shim. On Windows, it checks the per-user GitHub Copilot CLI installation and can use the OpenCode 2 desktop app’s `resources\opencode-cli.exe`. Claude Code can also use an installed native version or the native CLI bundled with a matching Claude Code editor extension.

Use `CRABFORGE_AGY`, `CRABFORGE_CLAUDE`, `CRABFORGE_COPILOT`, `CRABFORGE_OPENCODE`, `CRABFORGE_GROK` or `CRABFORGE_QWEN` to select a trusted CLI explicitly. Restart Crabforge after changing the environment. The OpenCode launcher needs version 2 or later for `--standalone`. Discovery does not check sign-in or import credentials. Claude and Copilot gateway sessions use the gateway’s model and key. Native account sign-in stays with each official client.

## Client catalogs and compaction

`model context` and `model output` accept a qualified model or a quoted `provider/*`. A missing size inherits the exact provider catalog value, then bundled models.dev metadata, after checking both manual levels. `--reset` removes just the selected override. Discovery clamps the advertised reply limit to the known context. Translation to Anthropic Messages preserves explicit output requests. When the client omits the limit, the gateway supplies the selected upstream’s effective reply limit, falling back to 16,384 within the known context.

`group set review --context 200k` sets a fixed advertised window. `smallest` follows the smallest known member window and `largest` restores the default. The smallest known reply limit applies within the group window. Changing these options without listing members preserves the group’s routing strategy. Group copies, renames and shared definitions carry the window and compaction threshold.

```sh
crabforge-cli model window pi "*=128k" group/review=200k
crabforge-cli model window pi off
crabforge-cli model compact-at "openai/*" 300k
crabforge-cli group set review --compact 150k
crabforge-cli model compact 400k
crabforge-cli model compact codex 300k
crabforge-cli model compact codex every
crabforge-cli model compact-pct claude 65
crabforge-cli model compact grok 300k
crabforge-cli model compact-pct grok 65
crabforge-cli model compact-pct qwen 80
```

`model window CLIENT` reads that client's overrides. Providing values replaces the set. A single size applies to all models. Lookup checks the qualified ID, upstream model name, provider wildcard and `*` in order. A group uses its own entry. These values affect the client catalog after group resolution. Use `/agent/CLIENT/v1/models` to inspect the client view and `/v1/models` for the shared view.

Codex, Claude Code and Grok Build use the group’s `--compact` value, then the smallest explicit member threshold, then the client policy, then the shared policy. A model threshold overrides the provider wildcard. `--compact default`, `model compact-at ID --reset` and `model compact CLIENT every` restore inheritance at each level. The default `on` uses 272,000 tokens for larger known windows, except for explicitly sized windows, Claude models and all-Claude groups in Claude Code, and Grok Build under the shared automatic policy.

`window` uses the catalog’s default `context_window`. `off` selects the larger `max_context_window` when available. Both defer automatic compaction to the client unless a threshold or percentage applies. Manual model, group and client windows take precedence over catalog extensions. Thresholds at or above the window add no earlier limit.

`compact-pct` accepts 1–100 or `default`. Codex receives a rounded-down token count. Claude Code receives `CLAUDE_AUTOCOMPACT_PCT_OVERRIDE` and supports per-model `autoCompactWindow` values between 100,000 and 1,000,000 in generated settings.

Grok Build reads `[model."crabforge/<id>"]` in `$GROK_HOME/config.toml` (default `~/.grok/config.toml`). Without an explicit Grok policy or numeric threshold, the client retains its native 85% default. For a 1,000,000-token window and a 300,000-token threshold at 65%, the generated `auto_compact_threshold_percent` is 19. Values round down with a minimum of 1. A full 100% leaves the field unset. Manual values in a model or `[session]` take priority.

Qwen Code reads `$QWEN_HOME/settings.json` (default `~/.qwen/settings.json`). Crabforge runs `--version` on the selected Qwen launcher and falls back to the presence of a `providers` object if the version is unavailable. Version 0.x reads `modelProviders.openai` and one `context.autoCompactThreshold` fraction for all models. Version 1.x reads `contextWindow` and `maxOutputTokens` from each `providers.crabforge.models` entry. Generated output limits respect the effective context window, including manual window changes. Each field retains its own manual overrides. Migration removes the previously generated fraction. `agent grok` and `agent qwen` use isolated client homes and set `CRABFORGE_GATEWAY_KEY` for the launched process. When launching native profiles directly, supply this variable in the client environment.

Reapplying a profile updates the selected files. Codex reads `context_window` and `auto_compact_token_limit` from the generated catalog or `/v1/codex/models`. OpenCode uses `limit.context` and `limit.output` with its own compaction policy. Pi, Oh My Pi and DeepSeek Harness use `contextWindow` and `maxTokens`. Crush uses `context_window` and `default_max_tokens`. Restart clients that cache catalogs at startup.

Crabforge records a SHA-256 digest of the generated OpenCode provider under the gateway data directory. If the provider was edited, refresh preserves existing model entries and adds missing ones. Claude Code, DeepSeek Harness, Grok Build and Qwen Code use receipts for generated settings so subsequent writes can preserve manual changes. Saved profile selections and receipts exclude gateway credentials.

After setup, `crabforge-cli agent <client> --saved` reads the saved model and any supported reasoning settings for `codex`, `claude`, `agy`, `gemini`, `grok` or `qwen`. The launcher passes the gateway credential through the child process environment. Codex accepts `--profile <name>` for a managed `<name>.config.toml` in `CODEX_HOME`. Claude Code, Grok Build and Qwen Code accept `--profile <path>` for a configured file. The settings MCP and current model sync edit the default files only. Running `crabforge-cli agent agy` without a model or `--saved` uses the official CLI account.

For [Antigravity CLI](antigravity.md), use the literal catalog ID. The launcher encodes spaces, apostrophes, Unicode and collection prefixes. Assign a different listing ID for `?`, `#`, `%` or `\`. Translated `agy` turns preserve tool schemas and call IDs, convert replayed function results into client turns and omit Gemini signatures and private reasoning. These compatibility rules apply only to `agy`.

`crabforge-cli agents agy-subagent group/review` sets `agy_subagent` for built-in Gemini requests from subagents, swarm workers and a main session switched to a built-in model. Qualified custom selections, explicit key aliases and account pins keep their routes. The target must support conversation and be accessible to the caller. Otherwise the gateway checks the original request normally. Admission, budgets and accounting use the selected route. Run `crabforge-cli agents agy-subagent --clear` to clear the override.

[Fast Tools](antigravity.md#fast-tools) is an optional local stdio plugin shared by Antigravity CLI and desktop. It starts disabled. Enable it only for trusted workspaces because checks and edit verification run shell commands as the current user. The HTTP gateway does not publish these tools.

Codex merges provider settings from `$CODEX_HOME/config.toml` into launch overrides and named profiles. Setup and launch reject inherited authentication, nonempty headers and query parameters under `model_providers.crabforge`. An inherited `model_catalog_url` must match this gateway's `/v1/codex/models`. Generated profiles, portal snippets and gateway launches set `request_max_retries` and `stream_max_retries` to zero. This prevents Codex from silently resubmitting a turn after an HTTP error or interrupted stream. The gateway applies its own fallback rules.

`crabforge-cli agent gemini <model-id>` launches the installed [Gemini CLI](https://geminicli.com/docs/get-started/installation/) against the local `/agent/gemini` endpoint. Set `CRABFORGE_GEMINI` to the executable path for a custom installation. The launcher sets `GEMINI_CLI_HOME` to `agents/gemini` under the Crabforge data directory, selects API-key authentication and passes the key through `GEMINI_API_KEY`. It rejects ACP mode and additional model flags. The CLI keeps its own workspace trust prompts. The launcher preserves `.gemini/settings.json`, `.gemini/.env` and Antigravity configuration. Discovery checks for the executable because Antigravity also creates `.gemini`.

`crabforge-cli client-setup gemini --model <model-id>` saves the selection in `gemini-gateway.json`. Launch it with `crabforge-cli agent gemini --saved`. A named profile limits the model choices available to the settings MCP and current model sync. Standalone setup follows the live catalog. Launch checks the current route and local listener again. The file contains no credentials. Run `gemini` directly to use your usual Google account.

### Saved Grok and Qwen profiles

`crabforge-cli agent grok --saved` and `crabforge-cli agent qwen --saved` verify the saved address, provider and selected model. The launcher rebuilds the available gateway menu in a separate home for each source file. It follows model and group renames and leaves personal providers in the original file. A disabled selection stops the launch. Use `--file <path>` during setup and `--profile <path>` at launch to select the same custom file.

`crabforge-cli client-setup grok --model <model-id> --effort high` saves the model and reasoning level together. Grok choices include `none`, `minimal`, `low`, `medium`, `high`, `xhigh` and `max` where supported by both the route and native menu. An unavailable explicit level stops the write. When switching models without `--effort`, Crabforge keeps a compatible level, fits it to the nearest supported reasoning level or clears it if none is available. Choose **Automatic** to clear the saved level. A `--saved` launch rejects additional `--effort` and `--reasoning-effort` flags. Grok disables campaigns for explicitly selected defaults and can issue a separate request to generate the session title.

Grok checks global and model authentication headers, provider references and credential parameters in the URL query. Qwen checks global authentication, per-model credentials and generation settings that could override the connection. For Qwen 0.x, give personal models and gateway models distinct IDs. A conflict leaves the original settings and ownership receipts intact.

### Pi and Oh My Pi profiles

Pi and Oh My Pi preserve unrelated providers and refuse conflicting credentials in the `crabforge` provider. Pi also checks for a stored `crabforge` credential in the gateway profile's `auth.json`. A custom model protocol can retain its API prefix only on the selected gateway and client path. To resolve a conflict, move personal credentials to a separate provider or profile before relaunching.

Profile catalogs and protocol history files have a 16 MiB read limit per file. JSON documents with duplicate fields or trailing data stop the update. Oh My Pi checks the profile settings and scope recovery history before publishing a nonempty catalog. Keep the managed files and profile directories free of symbolic links and Windows junctions.

## Provider limits

Choose **Request limits** on a provider card or run `crabforge-cli provider` with one of the commands below. Replace `work` with the provider ID. Omit the value to inspect the saved settings. `account-concurrency work` also lists local account IDs or API key fingerprints without contacting the provider.

| Command after `crabforge-cli provider` | Provider field | Scope and range |
| --- | --- | --- |
| `concurrency work 2` | `max_concurrency` | Concurrent requests per credential, 0–1,000. `set work concurrency=2` is equivalent. |
| `account-concurrency work primary 1` | `account_concurrency` | Concurrent requests for a single account ID or fingerprint, 0–1,000. |
| `at-once work 3` | `max_accounts` | Distinct credentials in use simultaneously across the provider, 0–1,000. |
| `sessions work 8` | `max_sessions` | Active conversations per credential, 0–1,000. Successful conversations expire after 30 idle minutes. |
| `rpm work 60` | `max_rpm` | Requests per minute per credential, 0–10,000. |
| `queue work 4 15` | `queue_limit`, `queue_wait` | Up to 10,000 waiting requests per credential and up to 3,600 seconds per wait. Omitting the seconds preserves the previous timeout. |

`0` or `off` removes the specified bound. `concurrency work default` and `at-once work default` restore [plugin defaults](subscription-plugins.md#executable-protocol-v1) where available. `account-concurrency work primary default` removes the account override. An explicit zero overrides an inherited positive value. Clear the corresponding field in the desktop dialog to restore inheritance.

All models and gateway keys share the limits of the selected credential within one gateway process. A group checks eligible accounts and models for available capacity before waiting. An explicit account pin, a manual selection or a strict binding narrows the choices. A direct request waits for its selected provider when busy. A refusal can advance to a configured fallback. Existing streams retain their slots until HTTP EOF or disconnect. Catalog publication updates limits for waiting requests and preserves active exchanges. A rotated API key has a separate fingerprint and queue.

The gateway reserves capacity before sending. Only submissions consume RPM. Classification, token counting, retries, authentication negotiation and additional media exchanges each consume a request. The rolling window includes a one-second allowance for connection setup. An RPM wait lasts at most 120 seconds or the configured queue timeout, whichever is shorter. The initial capacity wait precedes the first-content deadline. Subsequent HTTP exchanges in one attempt keep the same concurrency slot and enter the RPM queue in submission order.

While a request waits, the gateway rechecks eligible alternatives as slots open and cooldowns change. A new `Retry-After` window wakes waiters. The gateway rechecks the original model ID before the first submission and releases an unsent reservation without charging RPM. A cooldown alone does not start a queue. If a later group member goes first, its stream uses the configured first-content deadline while an eligible fallback remains. The last eligible member in dispatch order uses the ordinary transport timeout.

When a limit drops, active streams keep their slots. The gateway checks pending reservations again immediately before submission. Dispatched requests take precedence, followed by earlier reservations. An invalidated slot or account reservation returns HTTP 503. A new conversation over the revised session cap returns `account_sessions`. Neither consumes an RPM allowance.

| HTTP 429 code | Client behavior |
| --- | --- |
| `queue_full`, `queue_timeout` | Retry after the interval in `Retry-After` or choose a different route. |
| `rpm_limit` | `Retry-After` gives the projected delay in whole seconds, rounded up. |
| `account_sessions` | Continue an existing conversation or wait for one to expire. The response carries `X-Should-Retry: false`. |

## Gateway keys

The owner credential in `gateway.key` grants local access to inference and account queries. **Gateway → Gateway keys** manages named client credentials. Protected requests require authentication, including requests from loopback. The supported headers are `Authorization: Bearer …`, `x-api-key` and `x-goog-api-key`. Conflicting credentials fail authentication. Only a named key with an explicit administration role can call the management API.

```sh
crabforge-cli gateway-key add Review --model group/review
crabforge-cli gateway-key add Laptop --key -
crabforge-cli gateway-key list
crabforge-cli gateway-key models <id> group/review openai/*
crabforge-cli gateway-key accounts <id> work/main
crabforge-cli gateway-key quotas <id> on
crabforge-cli gateway-key access <id> read-only
crabforge-cli gateway-key access <id> full
crabforge-cli gateway-key move <id> 1
crabforge-cli gateway-key off <id>
crabforge-cli gateway-key rotate <id>
crabforge-cli gateway-key on <id>
crabforge-cli gateway-key remove <id>
```

Generated credentials contain 32 random bytes and are returned once. `--key -` on `add` or `rotate` reads a credential from standard input. It must contain 8–256 printable ASCII characters without spaces, cannot start with `sk-forge-` and must differ from the current client and configured provider keys. `gateway-keys.json` stores a SHA-256 digest, four-character suffix, stable ID, display name, permissions and counters. The registry holds up to 256 keys and 512 KiB. The gateway reloads it at authentication. Disabling, rotating or deleting a credential affects new requests. Rotation keeps the ID and limits. Session affinity and signed video jobs are scoped to the issuing key ID.

Model grants accept `provider/model`, `provider/*`, `group/name` and `group/*`. `all` clears the restriction and `none` blocks inference. A group grant lets the client address that group. Direct calls to a member require their own grant. The gateway filters discovery, direct calls, classifier requests and fallback routes. Account restrictions also apply within nested groups. A selected provider account permits that provider’s models when the key has no model restriction. An explicit model from a second provider allows that model on the second provider. A key limited to groups retains the group requirement.

`accounts` lists available pins. `gateway-key accounts <id> provider/!account` excludes that ID. `gateway-key groups add Team work/main work/backup` saves a reusable set in `gateway-account-groups.json`. Use `@Team` to allow it or `!@Team` to exclude it. Quote arguments with shell metacharacters. `groups set` replaces the members, `groups list` lists the sets and `groups remove` deletes an unreferenced set. Positive grants bind to the selected plugin authorization revision or API key fingerprint. Reauthorization or provider key rotation invalidates the old grant. Remove a stale pin before adding its replacement. Exclusions take precedence.

The classifier configured for an authorized group can run without a separate direct model grant. Its calls use the caller’s account restrictions and budget. A discovered group requires access to every enabled member. `gateway-key kinds <id> chat` filters catalog results by conversational capability. It leaves explicit model grants in force. `kinds <id> all` restores the full permitted catalog. `models <id> none` rejects model requests and discovery with HTTP 403 and `gateway_key_mcp_only` before the gateway reads the body.

Provider and routing group renames carry grants, exclusions and budget scopes through the saved aliases. Provider renames also carry reusable account group memberships and account-window pins. Remove references to a deleted provider or group before reusing its name. Existing credential bindings still require the original authorization revision or key fingerprint.

`move` changes display order. Position 1 puts the key first. `access <id> read-only` restricts an existing key to `GET` requests for `me`, `limit`, `concurrency`, separately authorized `quotas` and eligible [route events](#live-route-events) under `/v1/crabforge/` or `/v1/magpie/`. This removes administration and issuance privileges. Restoring `full` access retains the configured grants and limits. Reassign privileged roles separately. Read-only keys cannot list models, retrieve video jobs or subscribe to MCP events.

### Per-key model and routing settings

Expand the client in **Gateway → Gateway keys**. Select a permitted target in **Model aliases**, enter its client-facing name and save. **Routing strategy** and **Service tier** apply to subsequent requests. Omit the value of any of these CLI commands to inspect the key.

```sh
crabforge-cli gateway-key aliases <id> Daily=group/review Quick=openai/gpt-4.1
crabforge-cli gateway-key routing <id> free-cheap
crabforge-cli gateway-key tier <id> fast
```

`aliases` replaces the whole map. Use `none` to clear it. A key accepts up to 200 case-insensitive names of at most 120 UTF-8 bytes each. Names cannot contain whitespace, control characters or `*`, or start with `re:`. Targets are qualified model or group IDs of at most 300 bytes. Aliases replace the target’s catalog entry and resolve once on input. A name matching another model takes precedence for that key. Grants, account restrictions and budgets apply to the resolved route. Responses and usage records retain actual model IDs. Narrowing permissions can make a saved alias unavailable.

`routing` accepts `follow`, `order`, `rotate`, `weight`, `smart`, `usage`, `pace`, `drain`, `pace-drain`, `fast`, `cheap`, `free`, `expiring`, `free-cheap`, `fit` (also `small`) and [local strategies](#local-routing-plugins). See [ranking](#ranking). The override applies to the group the client requests. Manual picks, nested groups, configured fallback groups and explicit plugin policies keep their own settings. Each override has its own rotation state. `weight` uses current or saved member weights, defaulting to one. `follow` uses the issuing key’s current strategy when present, then the group’s strategy. Aliases and service tiers are local to each key.

`tier` controls the top-level `service_tier` on OpenAI Chat Completions and Responses requests. `follow` uses the client’s request. `standard` removes the field. `fast` requests `priority`. `ultrafast` falls back to `priority` for unconfirmed bare model IDs, Codex models and catalogs that omit support for that level. A destination with an explicit list of supported tiers receives only an advertised override. Each fallback starts from the original request. `GET /v1/crabforge/limit` reports `routing` and `serviceTier`. The upstream may serve a different tier or omit it.

### Request and conversation limits

```sh
crabforge-cli gateway-key concurrency <id> 3
crabforge-cli gateway-key sessions <id> 8
crabforge-cli gateway-key concurrency <id> off
```

Both commands accept 1–1,000 or `off`. Omit the value to inspect the key. The desktop exposes both controls under **Gateway keys**. Each running gateway keeps its own counters. Compatible catalog refreshes retain them. Restarting the gateway clears them.

`concurrency` applies to model requests, including image generation, audio and embeddings, and to built-in image analysis, web searches and page reads. Token counting, discovery and library tool calls are exempt. A request waits for capacity on both the caller and its issuer. Eligible requests proceed in arrival order. Raising or removing a cap releases eligible requests already waiting. Lowering a cap lets admitted requests finish. The gateway checks the latest cap before reserving budget and rechecks waiting credentials every two seconds.

Classifiers and retries share the original slot until the HTTP response ends or the caller disconnects. A stream can settle its budget at a protocol terminator such as `[DONE]` while the connection still occupies a slot. Waiting requests occupy part of the gateway’s overall 16-request capacity. The gateway can return HTTP 429 when that capacity is full.

`sessions` counts conversational requests by client and conversation. The gateway checks the Codex parent thread ID, native session headers and the gateway session header in that order. Without an ID it hashes the opening message. Clients that rewrite or omit earlier messages should send a stable session ID. A successful conversation stays active for 30 minutes after its last completed request. New conversations beyond the cap receive HTTP 429 with `gateway_key_sessions` and `X-Should-Retry: false`. Existing conversations can continue. Cancelled or failed requests do not establish a new idle conversation.

`GET /v1/crabforge/concurrency` and `GET /v1/magpie/concurrency` return `requests` including queued requests, `waiting`, `tools`, `active`, upstream counts in `data` and capped gateway-key counts in `keys`. Each counter contains `busy`, `waiting` and `limit`. `tools` is zero because the gateway does not hold a turn open between client tool calls. Requests appear oldest first. `slot` indicates a capacity wait, `rpm` a rate-limit wait and `upstream` a reserved or active exchange. Attempt telemetry records `queued_ms` separately from elapsed time. The first attempt also includes any gateway-key wait.

The loopback owner can see session IDs and individual upstream accounts. A permanent key eligible for route events sees provider totals and request progress without session IDs or account names. Other keys see only their own requests, without provider details. Named keys can inspect only their own entry in `keys`.

### Live route events

Use a permanent read-only key for a status display. The owner and permanent keys with unrestricted model, account and MCP grants, no catalog filter and no usage budget can read this feed. Both `/v1/crabforge/` and `/v1/magpie/` support the following sequence. Peer tunnels cannot subscribe.

1. Read `GET route-events/snapshot`. Replace the display with `routes` and save `cursor`. The `active` count and cursor describe the same instant.
2. Open `GET route-events?after=<cursor>` as a server-sent event stream. Authenticate each request. `Last-Event-ID` takes precedence when reconnecting.
3. For each `route` event, save its `cursor` and replace the row identified by `route.id`. `kind` identifies `request_started`, `attempt_started`, `first_content`, `attempt_finished` or `request_finished`. Remove a row when its `phase` reaches `done`. A fallback increments `attempt` on the same row.
4. After HTTP 409 with `snapshot_required` or a streaming `reset`, fetch a new snapshot. The gateway keeps 512 events in memory. Restarting invalidates earlier cursors.

The feed includes timing, status and catalog names. It omits prompts, replies, raw user agents, session identifiers, credentials, account names and error text. Idle connections receive a heartbeat every 15 seconds. Named subscriptions share a registry read for each batch of changes and recheck permissions while idle. Revocation closes the subscription.

### Temporary credentials

The local operator can grant issuance with `gateway-key issuer ID on`. Use `gateway-key issue --from ID --ttl 30m --models group/review --tokens 50k --cost 2 --json` to mint a child, or omit `--from` for a temporary key owned by the local operator. `--accounts` and `--mcp` accept comma-separated grants. `--read-only` is available on `add` and `issue`. Temporary and read-only keys cannot issue credentials or administer the gateway.

An authenticated local owner or enabled permanent issuer can use `/v1/crabforge/keys` or `/v1/magpie/keys`. `POST` accepts `ttl` as a duration or an integer number of seconds from 60 through 2,592,000. Optional fields are `name`, `models`, `accounts`, `mcp`, `tokens`, `cost` and `readOnly`. Creation returns the full key once. `GET` lists the caller's own temporary credentials with masked values. `DELETE .../keys/ID` revokes one. Browser-originated requests are rejected. Expiration takes effect immediately. Locked registry access removes expired entries after an hour.

The gateway intersects the issuer and child permissions at authentication and rechecks access after upload. Issuer and child limits share an atomic reservation. A submitted request can still charge the issuer after child revocation. Turning issuance off prevents creation of additional keys. Disabling the issuer blocks its children and deleting it removes them.

### Account-group transfer

`gateway-key groups export <file>` writes an encrypted backup to a new file. `gateway-key groups import <file>` previews additions, and `--apply` applies additions when existing groups with matching names have identical membership. Both commands read the backup passphrase from standard input. The desktop file import requires the preview revision. Transfers validate subscription authorization revisions and translate API fingerprints only for matching provider credentials. The archive uses the Crabforge backup format with PBKDF2-HMAC-SHA256 and AES-256-GCM.

`gateway-key groups sync <url>` compares the local and remote membership lists with the last applied baseline for that destination. The preview reports changes on each side. The merge rejects conflicting edits, stale revisions and removal of groups referenced by a key. The desktop provides equivalent controls under **Gateway keys → Account groups**.

### Encrypted sync

The `provider sync`, `memory sync`, `gateway-key groups sync`, `profile sync`, `agents sync`, `agents sync-settings`, `settings sync` and `sync-definitions` commands can target the same encrypted file. A folder URL selects `crabforge.crabforge-backup` in that folder. A URL ending in `.crabforge-backup` or `.magpie-backup` addresses that file directly.

**Providers → Sync providers** shares HTTPS API catalogs by provider ID. The preview identifies each endpoint by protocol and origin, shows up to 16 model names and includes a digest of the catalog. A new entry starts disabled. Review the full URL and add credentials on the receiving device before enabling it. A newly added local provider needs a reviewed merge before automatic upload.

For an existing ID, every protocol URL, the model directory URL and the authentication header mode must match. Only the ordered model list, catalog ID and context limits merge. Crabforge backups also carry output limits and reasoning levels. Independent edits to the same catalog stop the merge. Deletions, keys, environment variable names, activation state, request limits and routing policies stay local. Existing Magpie credentials and unrelated fields are preserved in the encrypted file. Sync skips personal subscriptions, browser sessions, plugins, local models, remote gateways, unsupported mappings and URLs containing queries or embedded credentials.

Profile sync compares each named profile against its last agreed version at that destination. Independent additions, changes and deletions merge automatically. Conflicting changes to one name stop the merge. The preview lists client IDs, positions and model IDs. The first selection is the default where supported. Downloads update `client-profiles.json`. Applying a profile separately checks the current model catalog and native settings before editing any client files.

In a Magpie backup, profile sync reads explicit, nonempty selections (`only`, `picked` and `order`) for supported clients. It preserves other clients, library assignments and unrelated profile fields. A visibility filter that overlaps a local selection blocks the merge. The local library and its comparison file each have a 1 MiB limit.

**Quick client setup → Sync current models** merges the `agents` section. Each client's model and reasoning level form one selection. On the first merge the preview proposes the remote selection if one exists. Subsequent merges compare each selection with the last one agreed at that destination. Conflicting edits stop the merge. A newly connected client needs a reviewed merge before scheduled sync can change it.

Applying the preview updates existing managed client files. The preview lists skipped clients separately. A disconnected client, a private account route, an unavailable model or an incompatible pinned menu leaves both copies intact. Private routes include nested and mixed groups that reference personal ChatGPT accounts. Unknown client IDs, WSL entries, provider settings and unrelated Magpie fields are preserved. Credentials and project assignments stay local. For Antigravity CLI, the change takes effect on the next `crabforge-cli agent agy --saved` launch.

The gateway selection `agy.subagent` has a separate baseline at each destination. Its value is a qualified model or group ID. An empty string clears the selection. A missing field leaves the local selection intact. A pinned menu can block a main model change while a valid worker selection still merges. Fast Tools installation and approval stay local.

#### Client preferences

**Quick client setup → Sync client preferences** merges Magpie `agentFiles` by client and key path. `crabforge-cli agents sync-settings <url>` previews the same changes. Only existing files up to 1 MiB participate. The merge preserves comments and unrelated settings. Models, account data, environment variables, hooks, plugins and gateway configuration stay local.

| Client | File | Supported preferences include |
| --- | --- | --- |
| Claude Code | `settings.json` | Theme, spinner tips, notification channel, cleanup period, notes directory and permission rules |
| Codex | `config.toml` | Terminal theme, animations, verbosity, approval policy, restricted sandbox modes and writable roots |
| Pi | `settings.json` | Theme, thinking display, startup messages, image display and follow-up mode |

The first preview proposes the remote value for a shared key. Claude Code permission lists retain each side’s order and append missing items. Directory fields travel relative to the user’s home. Subsequent merges compare each key with its last agreed value at that destination and profile. Conflicting edits stop the merge. A missing key leaves its counterpart in place.

Use `sync-schedule agent-files status` to inspect the schedule. New preferences, permissions, directories, cleanup periods and sandbox changes require a reviewed apply. Before updating a local file, Crabforge saves an encrypted recovery copy under `client-settings`. Run `crabforge-cli agents undo-settings <claude|codex|pi>` to restore the last local copy. Recovery checks the current path and file contents and stops if either has changed since the update.

#### Server and library definitions

**Project MCP → MCP library → Sync server definitions** merges `library.mcp` by server name. The preview shows the transport, executable name or URL origin and a short digest. Downloads are disabled and unassigned. Review the full command, arguments, endpoint and environment references in the local editor before enabling a server. Project assignments and OAuth sign-ins stay on this device. Run `project-mcp library sync` to retry local assignments.

Sync skips OAuth-connected servers, unsupported transport fields, literal header or environment values, URLs with a query or fragment and detected credentials in arguments. Use references such as `${TOKEN}` or `Bearer ${TOKEN}`. Sync preserves enabled or assigned local entries and entries with pending or recorded project changes. Uploads create disabled definitions and preserve remote servers with notes, assignments or an enabled state. Newly added local servers require a reviewed merge before automatic upload. The local library, including comparison digests, is limited to 4 MiB.

| User library command | Backup section | Shared fields |
| --- | --- | --- |
| `crabforge-cli project-mcp library sync-definitions <url>` | `library.mcp` | Supported transports, parameters and environment references |
| `crabforge-cli commands sync-definitions <url>` | `library.commands` | Name, description and prompt |
| `crabforge-cli subagents sync-definitions <url>` | `library.subagents` | Name, description, prompt, optional model and effort, skill names and MCP references |
| `crabforge-cli rules sync-definitions <url>` | `library.rules` | Name, Markdown body and ordered file patterns |
| `crabforge-cli skills sync-definitions <url>` | `library.skills`, `library.skillGroups` | Name, embedded files with relative paths, Unix executable flags and ordered groups |
| `crabforge-cli plugin-bundles sync-definitions <url>` | `library.plugins` | Name, embedded files with relative paths and Unix executable flags |
| `crabforge-cli hooks sync-definitions <url>` | `library.hooks` | Name, description, event, matcher, command and timeout in seconds |
| `crabforge-cli environment sync-definitions <url>` | `library.env` | Variable names from the user library |
| `crabforge-cli instruction-sets sync-definitions <url>` | `library.instructions.sets`, `library.texts` | Stable ID, display name and Markdown |

Commands, subagents and rules arrive unassigned. The preview shows the text size and a short digest, plus the model or file patterns where applicable. Review the full text in the editor before assigning clients. A rule without patterns applies to every conversation. A merge skips an invalid scope, unsupported tool restrictions, plugin-owned entries, detected sensitive text and personal model references. Each local library has a 16 MiB limit including comparison digests.

Each destination tracks changes by name. New local names require a reviewed merge before automatic upload. A remote edit or deletion cannot replace a local definition with a client or project assignment, a publication record, a pending change or an import receipt. An assigned remote definition is protected from local changes. Conflicting edits to other entries stop the merge. Use `commands sync`, `subagents sync` or `rules sync` to retry local publication.

Skill sync requires a complete `SKILL.md` folder. Each skill can contain up to 16 MiB and 1,024 files and directories. The merged collection is limited to 32 MiB and 32,768 entries, with a separate 4 MiB index. Uploads count retained plugin attachments toward that total. Downloads enter the library unassigned. The editor and `skills list` show the snapshot path for reviewing scripts and attachments. `skills assign <name> --agent agy` publishes to Antigravity CLI. `skills sync` retries local assignments.

Use `crabforge-cli skills group <group> <skill>...` to move skills into one group, `skills group <name> --rename-from <old>` to rename it and `skills ungroup <group> [skill]...` to remove selected members or dissolve the group. These edits affect the library view only. Pass `--revision` with `group_revision` from `skills list` to check for concurrent edits. A backup import groups only newly imported skills.

Skill sync previews group positions and member order alongside folder changes. A new local group requires a reviewed sync. Incompatible groups or unavailable members cause sync to skip the group layout and continue with eligible folders. A missing group list in an older backup preserves previously synced groups. An explicit empty array can remove groups. Concurrent moves of the same skill to different groups stop the merge before publication.

Source paths and client assignments stay local. Windows preserves executable flags for later transfers to Unix. Sync skips incomplete or fetch-only entries, unsafe paths, common credential files and detected sensitive content. It never executes downloaded files or fetches a repository. An explicit `library.without` exclusion in Magpie stops the corresponding skills or MCP merge and preserves local definitions.

Plugin sync reads saved snapshots. Each bundle has the same 16 MiB and 1,024-entry limits as a skill. The remote 32 MiB and 32,768-entry limits cover both collections together. The local plugin index has a separate 8 MiB limit. Sync skips incomplete bundles, removed components and ambiguous remote manifests. Magpie names have at most 40 ASCII letters, digits, hyphens or underscores and start and end with a letter or digit. Other names stay local. Names that differ only in case stop the merge.

New uploads have `off: true` and no assignments. Existing project assignments and pending publications protect local bundles from replacement. Review the folder shown by `crabforge-cli plugin-bundles list` before assigning a project. Use `crabforge-cli sync-schedule plugins status` to inspect the independent schedule.

Hook sync previews the event and a short digest. It skips plugin-owned hooks, unsupported fields or events, invalid matchers and detected credentials. Each definition is limited to 64 KiB and the local library to 4 MiB. Downloaded commands remain unassigned. Review the command, event, matcher and timeout before assigning a client or project. Sync never runs a hook or writes native settings. `hooks sync` retries local publication. Even a hook assigned to a single project is protected from remote edits and deletions.

Variable sync uses Magpie’s `WithoutSecrets` format. New entries have an empty `value` and an empty `agents` list. Sync preserves existing values on either side and ignores the process environment. A deletion can remove an empty, unassigned name with no publication record. If two names differ only in case, resolve the ambiguity before syncing again. Windows treats those names as the same variable. `environment sync` retries local publication.

Instruction sets merge by ID. A new set retains the source order relative to other new sets and starts disabled with no recipients. Existing order, assignments, activation switches, client additions and memory publication stay local. A merge protects enabled or assigned sets from replacement, skips linked files and detected sensitive content, and leaves native files alone. The instruction library supports 1,024 sets within 4 MiB, including comparison records. See [User instructions](#user-instructions) for publication.

**Gateway → Sync gateway settings** compares each preference with its last agreed value. Different edits to the same field stop the merge. A reset to the default propagates like any other edit. Search alternatives are compared as one ordered list. Incoming model choices must be available in the receiving device's catalog. The running gateway picks up changes to routing timeouts on its next catalog refresh, normally within five seconds.

| Preferences | Fields in the encrypted `settings` object |
| --- | --- |
| Routing timeouts | `groupFirstToken`, `groupPatience`, `classifyTimeout` |
| Media models | `vision`, `imageGen`, `videoGen` |
| Search | `searcher`, `searcherThen`, `searchFirst`, `searchCount`, `searchApiPlan` |

Other fields in the remote object are preserved. Provider credentials, network access, the MCP router, session grants, conversation search opt-in, masking and local history stay device-specific. Magpie stores its search API plan separately, so `searchApiPlan` stays local for Magpie backups. Magpie also lacks a separate video disable switch. A preview that would write `videoGen=off` to a Magpie backup reports the incompatibility before writing.

| Storage | Destination | Credential and options |
| --- | --- | --- |
| WebDAV | `https://dav.example.org/backups/` | `--user team --password-env DAV_PASSWORD` for HTTP Basic authentication. Omit both for anonymous access. |
| S3 | `s3://team-vault/backups` | `--access-key-id ID --secret-key-env S3_SECRET`. Set `--region` for AWS or `--endpoint https://storage.example.org` for a compatible service. `--path-style` puts the bucket in the path. |
| Azure Blob | `azure://teamstore/vault/backups` | `--sas-env AZURE_CONTAINER_SAS` reads a container SAS URL or token. `--account-key-env AZURE_STORAGE_KEY` reads a Base64 storage account key. The container must exist. |
| GitHub | `github://owner/private-repo/backups` | `--token-env GITHUB_TOKEN`. The token needs repository metadata access and Contents read access for preview and write access for commits. `--branch NAME` selects an existing branch. The default is the repository's default branch. |

The credential flags ending in `-env` name environment variables. An interactive terminal can prompt for the S3 secret, Azure credential or GitHub token when the flag is omitted. The encryption passphrase is a separate hidden prompt or the first line of standard input. The desktop clears the storage password or token when the storage type, destination URL, endpoint or account changes. Credentials in the destination URL and HTTP redirects are rejected. HTTP is supported only on numeric loopback addresses.

For Azure Blob, grant read access for previews and create and write access for uploads. In the desktop app, paste a complete container SAS URL in the masked credential field to fill an empty destination. For a subfolder or a specific file, enter the destination first. A full SAS URL must match the selected endpoint and container. Use `--endpoint https://teamstore.blob.core.chinacloudapi.cn` for Azure China or `--endpoint http://127.0.0.1:10000/devstoreaccount1` for Azurite with the `devstoreaccount1` account. Changing the credential for the same object preserves the sync baseline.

1. Run the sync command and review the reported changes. Preview does not write the remote object.
2. Repeat the command with the same destination and `--apply <revision>`. Supply the revision from that section's preview. Any update to the shared file invalidates pending previews for that file.
3. If the file changed, preview again. The client reads back each upload and compares its bytes with the encrypted payload before applying local changes.

WebDAV, S3 and Azure Blob use `If-None-Match: *` for creation and `If-Match` with a strong ETag for replacement. S3 uses AWS Signature Version 4. The default signing region is `us-east-1`, or `auto` for Cloudflare R2 endpoints. Numeric endpoints and dotted bucket names use path-style addressing by default. GitHub stores the encrypted bytes through the Contents API. The client checks repository privacy, repository ID and default branch before writing and supplies the previous Git blob ID for updates. Each write creates a commit. The encrypted object size limit is 64 MiB.

### Scheduled sync

Each section has an independent schedule. The initial `--apply <revision> --every <minutes>` verifies the preview and completes the merge before saving the destination. Accepted intervals are 3, 15, 30 and 60 minutes. Zero saves the destination for manual use. A one-off preview or apply leaves any saved schedule in place. Only the local CLI and desktop app manage these settings.

`crabforge-cli sync-schedule <providers|memory|groups|profiles|agents|agent-files|mcp|commands|subagents|rules|skills|plugins|hooks|environment|instructions|settings|usage> status` reports the destination without URL options, the interval, the most recent attempt and successful sync, and the earliest next attempt. Times are Unix seconds. `now` merges the saved section immediately, `manual` pauses automatic runs, a numeric interval resumes them and `off` forgets the destination. The remote object and local comparison files remain available. If the device cannot decrypt a saved record, status reports `unavailable`. One-off sync remains available. Forget the damaged record before saving a replacement.

Saving a destination stores the storage credential and backup passphrase on this device. Windows protects the record with user-scoped DPAPI. Other platforms use AES-256-GCM with a separate private key file in the application data directory. Protect that directory as a unit. To rotate credentials, preview and apply the destination again with the new credentials and interval. GitHub schedules bind to the reviewed repository ID and branch.

The gateway checks schedules 20 seconds after startup and once per minute thereafter. One scheduled merge runs at a time per data directory. A conditional write conflict triggers one new read and merge. Ambiguous write failures and verification failures end the attempt. HTTP 429 and 503 defer saved runs according to `Retry-After`, up to six hours. Without a usable delay, the interval doubles up to 30 minutes or the configured interval, whichever is longer. The next eligible time persists across restarts. Pausing or forgetting a schedule cancels pending work at the next revision check. A write already sent to the storage service may complete.

### Budget windows

```sh
crabforge-cli gateway-key limit <id> week --tokens 2m --cost 20
crabforge-cli gateway-key limit <id> add 5h --tokens 200k --count-cache
crabforge-cli gateway-key limit <id> add month --model openai/* --cost 30
crabforge-cli gateway-key limit <id> add account --account work/main --window weekly --stop-at 80
crabforge-cli gateway-key limit <id> list
crabforge-cli gateway-key limit <id> reset 2
crabforge-cli gateway-key limit <id> remove 2
```

Up to five limits apply together. `day`, `week` and `month` reset at local midnight, Monday and the first day of the month. `1h`–`8760h` and `1d`–`3650d` run for fixed elapsed intervals from creation or a manual reset. `total` requires a manual reset or a higher cap to resume. Editing the caps for an existing window and model set retains counters. Setting a different window replaces a sole limit and starts a new cycle. Use `add` to keep the existing limits and add a distinct window or model set. `reset` without a number clears every counter, `off` removes every limit and numbered operations start at one. These changes leave the usage log intact.

An `account` limit uses the reset time reported for the specified account and exact window name. Only a new, valid reading from the original authorization can advance an expired window. Limits on a temporary key and its issuer share one reading per account and authorization during each check. `--stop-at` requires a known used percentage below the threshold. Missing readings keep counters in place. A refused call with an unknown reset receives a five-minute retry delay. A limit follows the account’s clock independently of which account answers the call.

`GET /v1/crabforge/limit` and `/v1/magpie/limit` describe only the authenticated caller. `limits` lists every window. `limit` selects the spent window that resets last, or the highest fraction used when none is spent. The response distinguishes reported usage, estimated reservations and remaining capacity. Timestamps are Unix seconds. Model-specific limits leave spent models visible in discovery. A direct request for one returns HTTP 429. Groups and fallback paths skip spent members.

Whole-key budgets reserve the request size in bytes divided by four, rounded up, plus mean reported output. Direct requests reserve applicable model budgets at admission. A group reserves a model budget when it selects a member, before dispatch. The gateway rechecks the caller and issuer, applies the selected tariff and includes usage reported by earlier attempts such as a classifier. Retries reuse the reservation. A more expensive fallback can increase it. Unselected members consume no budget.

Calls settle on observed stream termination, failure or cancellation using available counts. Cache writes count as input. Cache reads are excluded from the token cap unless `--count-cache` is set. Unpriced usage adds no estimated cost. A request admitted with capacity remaining may exceed a cap if actual usage exceeds the estimate.

Counters persist independently of `usage_history`. A filesystem lock serializes registry updates and each active reservation holds its own lock. If settlement repeatedly fails, measured counts can be stored in the reservation marker and recovered during the next locked registry operation. Reservations without recoverable counts are cleared when their locks are free. An abrupt exit or a failure of both writes can lose unsettled usage. Resetting a window invalidates prior reservations so a delayed completion cannot charge the new window.

## Client self-service

`GET /me` serves a bilingual static page. Its authenticated endpoint, `GET /v1/crabforge/me`, returns the caller’s permitted catalog, budgets, effective request and conversation limits and masking status. Read-only keys receive an empty catalog. When history is enabled the page also shows totals for today, seven days and thirty days using local calendar dates. A shared snapshot can lag by 15 seconds. The page keeps the key in memory, clears it on sign-out and omits hidden model IDs from scoped budgets. Copied settings refer to `CRABFORGE_GATEWAY_KEY` in the client environment.

`GET /v1/codex/models` returns Codex model records. A `client_version` of `0.166.0` or later selects the complete permitted catalog. Older or unrecognized versions receive a prefix of complete entries fitting in 1 MiB. `X-Crabforge-Left-Out` and `X-Magpie-Left-Out` report any omitted entries.

## Network sharing

`sharing status` reports saved settings. `sharing on` binds the configured port on `0.0.0.0` or `::` at the next start. Local client profiles retain the loopback address. Supply `--allow` once per IP address or CIDR network to replace the allowlist. An empty list admits all source addresses. `--allow all` clears it. `sharing off` retains the list for the next time sharing is enabled. The listener provides HTTP without TLS.

The listener checks the socket peer address, including IPv4-mapped IPv6 addresses. A network request requires a named key. On loopback, `Forwarded`, `X-Forwarded-For`, `X-Real-IP`, `CF-Connecting-IP`, `True-Client-IP` and `Tailscale-User-Login` remove local privileges. The gateway does not trust a forwarded address for authentication. A proxy must enforce its own client address policy. Account pins, the local directory and session routes require direct loopback. Peer tunnels use their separate peer allowlist.

An allowed peer with the gateway owner key can list and use shared models. ChatGPT subscription and browser routes remain local, including through aliases, former IDs and nested groups. Mixed groups route peer requests only to eligible shared members.

## Management API

`gateway-key admin <id> local` grants management from a direct loopback connection with a loopback Host header. `any` also accepts permitted network connections when sharing is enabled. `off` revokes the role. Set roles in the desktop app or CLI. The API rejects browser requests carrying `Origin` or `Sec-Fetch-*`, peer tunnels and changes to administrator keys. Responses use `Cache-Control: no-store`. Use `Authorization: Bearer …` and send JSON objects for POST requests. Both `/v1/crabforge/admin/` and `/v1/magpie/admin/` accept these paths.

| Method and path | Operation |
| --- | --- |
| `GET providers`, `GET accounts`, `GET login/usage` | Inspect provider metadata, selectable accounts and quotas. Provider credentials are omitted. |
| `GET routing-plugins` | Inspect module IDs, runtime, enabled state, qualified strategy names, `onUsage` support and per-module `orders`, `rows`, `failures` and `dropped` counters. Source and options stay local. |
| `POST provider/{action}` | `save`, `delete`, `name`, `on`, `off`, `arrange`, `models`, `list`, `efforts`, `route` and `refresh`. `save` can create an HTTP provider or edit its endpoints and settings. `refresh` accepts `id` and reads an HTTP model directory using the configured credential. |
| `POST provider/model-id` | `{"id":"relay","model":"vendor-model","name":"daily"}` changes the listed ID. Pass the current local ID and `name` set to `null` to reset it. |
| `POST provider/model-api` | `{"id":"relay","model":"daily","api":"responses"}` selects an API. `auto` restores discovery. |
| `POST provider/model-tier` | `{"id":"relay","model":"daily","tier":"fast","agent":"codex"}` changes a client preference. Omit `agent` to set the direct model default. A `null` tier clears the selected preference. |
| `POST provider/model-fast-offered` | `{"id":"relay","model":"daily","on":true}` advertises Fast. `false` restores automatic detection. |
| `POST provider/concurrency`, `provider/at-once`, `provider/sessions`, `provider/rpm` | Send `{"id":"work","limit":2}`. Zero clears the bound. For `concurrency` and `at-once`, `null` restores the plugin default. `provider/save` also accepts the [provider limit fields](#provider-limits) for HTTP providers. |
| `POST provider/account-concurrency` | Send `{"id":"work","account":"primary","limit":1}`. Use `null` to restore inheritance or `0` to clear the cap for this account. |
| `POST provider/queue` | Send `{"id":"work","limit":4,"wait":15}`. `wait` is optional and measured in seconds. |
| `POST keys/{action}`, `POST login/{action}` | `keys/set` and `keys/remove` change a provider credential. `login/on`, `login/off` and `login/configure` edit a plugin account. `provider/accountcap`, `provider/windowcap`, `provider/usefirst`, `provider/route` and `provider/affinity` also accept an `account` ID. |
| `POST signin`, `GET signin/{id}`, `POST signin/{id}/cancel` | A local administrator can start Codex device authorization with `{"agent":"codex"}` over loopback. Pending responses include the vendor URL and code. The initiating administrator can poll or send `{}` to cancel. Authorization grants inference access only to the local owner. |
| `GET gateway-keys`, `GET gateway-keys/models`, `GET gateway-keys/mcp`, `GET gateway-keys/account-windows` | Inspect key metadata and available grants. |
| `POST gateway-keys/{action}` | `add-key` accepts `name`, optional `readOnly` and optional `models`, `accounts` and `mcp` arrays. `rename-key`, `rotate-key`, `models-key`, `accounts-key`, `mcp-key`, `kinds-key`, `quotas-key`, `limit-key`, `on-key`, `off-key` and `remove-key` identify the target with `id` or `key`. Creation and rotation return a generated credential once. |
| `POST gateway-keys/access-key`, `redact-key`, `concurrency-key`, `sessions-key` | Supply the target ID and the corresponding field `readOnly`, `redact`, `maxConcurrency` or `maxSessions`. Use zero to clear a numeric cap. |
| `POST gateway-keys/aliases-key` | Send `{"key":"<id>","aliases":{"Daily":"group/review"}}`. An empty object clears the map. |
| `POST gateway-keys/routing-key`, `POST gateway-keys/tier-key` | Send `{"key":"<id>","routing":"free-cheap"}` or `{"key":"<id>","serviceTier":"fast"}`. Use `follow` to reset either setting. |
| `POST gateway-keys/move-key`, `reset-limit-key` | Supply the target ID and a zero-based `index`. Omit the index on reset to clear all budget counters. |
| `GET account-groups`, `POST account-groups/{action}` | List groups or use `add`, `set` and `remove` with `name`. Creation and edits require an `accounts` array of pins. |
| `GET routing-groups`, `GET routing-groups/{id}` | Inspect the routing order or one group definition. |
| `POST routing-groups/tier` | `{"id":"review","member":"relay/daily","tier":"usual"}` follows the requested tier for one member. A `null` tier restores inheritance. Omit `member` to edit the group default. |
| `GET routing-templates`, `POST routing-groups/template` | Preview all six templates or create a group with `{"kind":"fast","name":"Quick replies"}`. Only `kind` is required. The server resolves members from its current catalog. |
| `POST routing-groups/{action}` | `create`, `update`, `save`, `copy`, `delete`, `switch`, `arrange`, `pick`, `defaults`, `show`, `share`, `import` and `refind`. Group fields use the routing share format. Partial updates retain omitted fields. Use `from` and the new `id` to rename. |

Personal ChatGPT and Antigravity profiles stay out of the management directory. Edit groups that reference a personal profile, including nested groups and classifiers, in the desktop app or CLI. A named key may use the shared members of a mixed group. Administrative template previews and subsequent catalog refreshes select only shared providers. Reordering shared entries preserves the positions of personal entries.

Changing a credential destination requires submitting a replacement key. Executable paths, credential environment variables and browser profiles are configured locally. Directory refresh and device authorization recheck the issuing administrator before saving the catalog. The gateway rechecks key permissions before returning delayed quota, account directory and self-service responses. Edit administrator, issuer and memory-enabled keys locally.

## MCP router

Set `mcp_router` with `crabforge-cli mcp-router on` or the desktop network editor. The default is off. The running gateway checks the saved switch on requests and again before dispatch. Restart the gateway to bind a changed listen address. `GET /v1/crabforge/mcp` lists permitted library server names. The hub at `/mcp/crabforge/hub` or `/mcp/magpie/hub` exposes tools as `server__tool`. Append `/{agent}` to select servers assigned to that agent. `/mcp/{server}` and `/mcp/run/{server}` accept original tool names. Each gateway has eight input slots and eight dispatch slots. Catalog reloads preserve those bounds.

Changing the router setting or the active router's listen address in the CLI or desktop synchronizes supported project assignments after saving the settings. A fixed port is required for generated project entries. For Codex, Claude Code, OpenCode, Grok Build and Qwen Code, sync writes one `crabforge` entry per project and client. Its URL adds a SHA-256 fingerprint of the canonical project path after the agent ID. A project URL filters discovery and dispatch by assignment. Key permissions determine which other URLs the caller can use.

The generated entry reads `CRABFORGE_GATEWAY_KEY` from the client environment. Turning the router off restores compatible native entries. Manual edits produce conflicts. A failed replacement preserves the previous managed entry unless the assignment was revoked, hidden or subject to new restrictions that the old entry could bypass. Settings stay saved. Resolve conflicts and retry with `crabforge-cli project-mcp library sync` or **Sync assignments**.

In library `headers` and `env` values, `${NAME}` reads a variable from the gateway environment when opening a transport. A missing or empty variable prevents the connection. For example, `{"transport":"http","url":"https://tools.example.org/mcp","headers":{"Authorization":"Bearer ${TOOLS_TOKEN}"}}` reads `TOOLS_TOKEN` once per session. Changes to the gateway process environment require a restart. Direct connections use the client's environment. OpenCode receives `{env:NAME}`. Codex supports a bearer token variable, whole-header variables and stdio variables with matching names.

Automatic restoration skips shared entries with literal header values or recognized inline credentials. Use variable references to keep credentials out of project files. Explicit `hub: "direct"` placement writes the supplied native values to the project. Avoid embedding secrets in command arguments, project paths or URLs.

The desktop library editor and the transport JSON supplied to `project-mcp library save` support these server settings.

| Field | Behavior |
| --- | --- |
| `hidden` | `true` removes managed entries and excludes the server from gateway discovery and invocation. Assignments are retained for reactivation. |
| `hub` | `direct` keeps the server in each client's native file and excludes it from the gateway. `shared` follows the router switch. |
| `disabled_tools` | An array of original tool names. The router filters discovery and calls, including calls using `/mcp/run/`. Direct assignments with exclusions require Codex's native `disabled_tools` support. |
| `idle_timeout` | Idle time in seconds before a pooled transport expires. Zero or an omitted value selects 600 seconds. |
| `keep_alive` | `true` skips idle expiry. Omit a positive `idle_timeout` when using this option. Capacity, server edits and shutdown still apply. |

The client uses JSON-RPC over HTTP POST. Supported methods include `initialize`, `ping`, `logging/setLevel`, `tools/list` and `tools/call`. A GET with `Accept: text/event-stream` subscribes to `notifications/tools/list_changed`. Up to 16 streams share one library and authorization monitor. It checks visible library entries and assignment changes about every two seconds while clients are subscribed. The gateway also listens for upstream changes on stdio and legacy SSE sessions and opens an event stream for Streamable HTTP servers that advertise `tools.listChanged`. Subscribers receive a refresh signal scoped to their key and project. Revoking a key or changing its permissions closes its subscriptions and discards its idle transports.

Agent hubs for clients without built-in search offer `find_tools` and `call_tool` when the caller can use more than ten tools. Tools marked `anthropic/alwaysLoad` or `antigravity/alwaysLoad` stay visible. The unscoped hub serves all permitted schemas unless the URL includes `?tools=on-demand`. Use `crabforge-cli mcp-router --tools all` to set `mcp_all_tools` to `true` or `--tools on-demand` to restore the default. This setting applies immediately.

Call `find_tools` with `{"query":"create issue","server":"work"}` to search a server or omit `server` to search all permitted tools. An empty query lists names. `call_tool` accepts `{"name":"work__create_issue","arguments":{"title":"Review release"}}`. Original qualified names remain callable directly. Search and name lookup reuse filtered indexes for up to 30 seconds within a 4 MiB cache. An upstream change notification, a fresh listing or a new connection invalidates the previous index. Calls still recheck permission and server configuration before submission.

Hub initialization names permitted servers and reuses summaries from their current sessions. It allows up to five seconds to list servers with missing or invalidated summaries. Only completed listings contribute tool names and short descriptions. The first line is limited to 250 characters and the whole message to 2,000. The upstream title, description or first line of instructions is included only for a caller with full access to that server and no disabled tools. Reconnecting an upstream event stream invalidates earlier summaries and search indexes because a notification may have been missed.

Hub discovery reads up to four servers in parallel with a shared 40-second deadline for `tools/list`. Each server must return every page successfully to contribute tools. If some servers fail, search reports the incomplete listing and `call_tool` requires an exact `server__tool` name. Partial catalogs are never cached. If every configured server in scope fails, the listing request returns a server error.

The gateway selects a configured stdio, Streamable HTTP or SSE transport. Upstream sessions are isolated by key, policy, agent, project and server configuration. The pool holds up to 32 sessions. Expanded header or environment names and values share a 64 KiB limit per server. Each message is limited to 2 MiB, and dispatch times out after 120 seconds. Discovery reads all pages on one session. HTTP session expiry can restart discovery on its first page. Interrupted exchanges discard their transport, and a submitted invocation is never replayed by the gateway.

`notifications/cancelled` cancels a matching active request. Match the original path, credential, request ID and `Mcp-Session-Id` when supplied. For concurrent callers sharing a key, distinct session headers or request IDs allow independent cancellation. A cancellation, timeout or disconnect can occur after the upstream tool has started work.

`gateway-key add Reader --model none --mcp files/read_file` issues a tool-only key. `gateway-key mcp <id> files search/query` replaces its scope with every tool on `files` and just `query` on `search`. `all` clears the restriction. `none` rejects all MCP endpoints with `gateway_key_no_mcp`. Unrestricted keys can use shared library servers when the router is enabled. Servers with a local OAuth sign-in require the owner key over loopback. Model budgets do not meter external tool operations.

### Remote MCP sign-in

In **Project MCP → MCP library**, select **Web sign-in** on a shared HTTPS server. Check the server origin and complete authorization in the system browser. For a service that requires a pre-registered public OAuth client, enter its client ID. Leave the field blank to register dynamically. Remove any manual `Authorization` header before signing in.

The CLI uses the `revision` of the selected entry. Run `accounts` before each change to get the latest revision and local account IDs. This command reports labels, the active account and renewal status without displaying credentials.

```sh
crabforge-cli project-mcp library accounts files
crabforge-cli project-mcp library sign-in files --revision <revision> --label Work
crabforge-cli project-mcp library accounts files
crabforge-cli project-mcp library use-account files <id> --revision <revision>
crabforge-cli project-mcp library sign-out files --account <id> --revision <revision>
```

**Add account** or `sign-in --label <name>` adds and selects a new sign-in. Each server supports up to 32 names. Signing in again without a label replaces the active credentials. **Switch account** lets you select an existing account or sign out of one. Removing the active account selects the earliest remaining entry. The CLI command `sign-out` without `--account` removes every sign-in for that server. Each switch invalidates previous sessions, including when switching back.

Use `--client-id <id>` for a registered public client. The provider must accept an ephemeral loopback redirect at `http://127.0.0.1:<port>/callback` and PKCE S256. Authorization discovery and token requests use direct public HTTPS connections. The browser callback expires after ten minutes. Gateway requests never launch an interactive sign-in.

While signed in, only native clients using the local owner key over loopback can discover or call this server through the gateway. Tokens stay in encrypted records under `project-mcp/oauth`. Windows uses user-scoped DPAPI. Other platforms use AES-256-GCM with a separate private `mcp-oauth.key` file. Project assignments and settings sync contain no OAuth credentials.

Before an upstream exchange, the gateway renews a token with at most two minutes left, or halfway through a shorter lifetime. Concurrent requests share the renewal. Temporary failures delay another attempt by 30 seconds to 15 minutes and honor a longer `Retry-After` up to 24 hours. On a 401 the gateway invalidates the rejected token. A submitted tool call is never repeated automatically. If a newly renewed token is rejected within 30 seconds, sign in again.

Signing out forgets the local credentials and invalidates pooled sessions. Changing the server URL or transport also removes the local authorization. To revoke the application's access at the provider, use the provider's account settings.

### Interactive tool confirmation

A library tool can ask the caller for input using `elicitation/create` during `tools/call`. This works through server and hub endpoints with stdio, legacy SSE and Streamable HTTP upstreams. Crabforge prefixes the message with the server name. It rejects other server requests, including `sampling/createMessage` and `roots/list`.

1. Declare `capabilities.elicitation` in `initialize`. Use `{"form":{},"url":{}}` for both modes or include just the supported mode. An empty object enables forms for older clients. URL mode requires an HTTPS URL without embedded credentials and a nonempty `elicitationId`.
2. Reuse the returned `Mcp-Session-Id` and send `Accept: application/json, text/event-stream` with `tools/call`. A call without questions returns JSON. The first question opens an SSE response on that POST. Keep reading it for further questions and the final result.
3. POST the JSON-RPC response with the question ID to the same path, using the same credential and session. Each ID is single-use. Respond with `accept`, `decline` or `cancel`. Only accepted forms can include `content`. HTTP 202 acknowledges receipt. The final result carries the original tool call ID.

Each question allows ten minutes for an answer. The gateway sends a heartbeat every 25 seconds and restarts the 120-second tool timeout after an answer. Cancellation, disconnection, permission withdrawal or a change to the selected server invalidates the pending exchange. The gateway checks access again before sending an answer upstream and before returning the tool result.

### Codex web.run

In **Quick client setup → Codex → Write client configuration**, set **Codex web.run** to **Live search**, **Cached only** or **Disabled**. **Keep profile setting** preserves the existing choice. A new profile starts with search disabled.

| Scope | Command |
| --- | --- |
| One launch, using a configured gateway model ID | `crabforge-cli agent codex <model-id> --web-run live` |
| Save the setting for `codex -p crabforge` | `crabforge-cli client-setup codex --web-run live` |
| Use only the relay cache | `crabforge-cli client-setup codex --web-run cached` |
| Disable search for this profile | `crabforge-cli client-setup codex --web-run off` |

Both commands accept `live`, `cached` and `off`. Omitting `--web-run` when refreshing a profile retains its search settings. For a saved profile, supply the gateway key through `CRABFORGE_GATEWAY_KEY`. The launcher sets the variable for its child process.

Codex CLI 0.177.4 exposes this tool through the experimental `standalone_web_search` feature. Crabforge uses standard Responses and a fixed `crabforge-web-run` marker in `x-openai-actor-authorization`. The gateway drops this header before upstream requests. A conflicting custom actor header stops the profile update. On routes translated to Chat, Messages or Gemini, the gateway maps namespaced client functions to flat names and restores the namespace in JSON and streaming tool calls. Conflicting names are rejected before submission.

For clients using Responses Lite, translation accepts one `additional_tools` item at the start of `input`, with the `developer` role and client functions or namespaces. `reasoning.context` can be `all_turns` in this form. Mid-conversation declarations, competing top-level tool lists and opaque reasoning history require a native Responses endpoint.

Codex clients that send `web.run` requests can use `POST /v1/alpha/search` or `POST /alpha/search`. The gateway accepts these paths with the MCP router off. Use a writable gateway key with access to the requested conversational model or group. A key with restricted tool access needs `crabforge:web-search/web_search`. `web_fetch` alone grants no search access. Run `crabforge-cli mcp-router --web-search off` to disable this endpoint and both MCP web tools.

The gateway resolves key aliases and manual group choices before routing. By default, a preferred Responses relay with `searches` enabled receives the request with its configured model name and credentials. The gateway retains opaque fields such as `encrypted_output` and restores masked values only in the visible `output` when restoration is enabled.

With [gateway search in conversations](#web-search-in-translated-conversations) enabled (`search_all: true`), live requests containing only web or image queries use the configured search plan when the caller has an eligible backend. The gateway skips the native relay for that request, even if the plan later fails. Account pins, cached or indexed searches and commands such as `open` retain the usual relay routing. Changing the switch invalidates pending Codex searches. Use `--search-all off` to restore the default.

* `settings.external_web_access` set to `false` or an object restricts the request to the relay's cached or indexed mode. If the relay cannot serve it, Codex receives an explanation. The gateway never runs a live search for that request.
* A request combining queries with `open`, `click`, `find` or another page action needs a compatible relay. If the relay cannot complete it, the gateway reports the limitation without sending a partial query to another search backend.
* Each query can specify `recency` in days. Managed search passes up to 3,650 days to search models and services that support date filters. `commands.response_length` accepts `short`, `medium` or `long`. It guides the summary and shortens snippets in `short` mode. Native relays receive the original options.
* For live searches, the gateway can process `commands.search_query` and `commands.image_query` entries with `q` and optional `domains`. In the provider stage of `auto`, a Kimi Code or GLM Coding Plan model tries its own search allowance before [automatic model search](#web-search-over-mcp). Selecting a specific backend overrides this preference. A local account pin confines the search to that account, including when an API plan has priority.
* Managed search returns text with `encrypted_output` set to `null`. The gateway reports unavailable tools in `output` with HTTP 200 so Codex can continue the conversation. Invalid requests, including duplicate JSON fields, return HTTP 400. A denied grant returns HTTP 403.

The request limit is 1 MiB, with up to 20 queries of 64 KiB each. Replies are limited to 2 MiB. Each relay exchange has 30 seconds. All queries share a 120-second execution deadline. Before returning a batch, the gateway rechecks the providers and manual group choices used by earlier queries. Withdrawing a route or changing one of those choices withholds the whole batch. Responses use `Cache-Control: no-store`.

### Web search over MCP

Run `crabforge-cli mcp-router on --web-search auto --search-count 6` or enable the MCP router and **Web search and page reading** in **Network settings**. Mount `/mcp/crabforge/web-search` or `/mcp/magpie/web-search` with the gateway key. The directory lists the server when the caller has an eligible backend and at least one tool grant. `--web-search off` disables both tools. Browser and peer requests are rejected.

`auto` selects a visible model the caller can use. The gateway checks the original model ID and actual HTTPS endpoint. It prefers models outside a `Retry-After` window, then uses the protocol order below and the configured provider order. Within a provider it favors smaller models and lower combined input and output prices. OpenRouter gives priority to Anthropic, OpenAI, Google and xAI models.

| Protocol | Recognized search services |
| --- | --- |
| Messages | Anthropic, DeepSeek and selected Claude models on Command Code |
| Responses | OpenAI, xAI, DeepSeek, Zhipu, Z.ai, Volcengine Ark and selected GPT, Muse Spark and Grok models on Command Code |
| Chat | OpenAI search models and OpenRouter's `web` plugin |
| Gemini | Google Search on the Gemini API |

When an automatic search fails or returns no eligible sources, the gateway tries the next available provider. Each query can use up to three distinct providers, one model each. Each submitted model turn counts toward usage. Changing a manual selection in an active group stops a queued search or image analysis from using the previous selection.

If a relay runs hosted search, enable the search switch in its advanced settings or run `crabforge-cli provider set work search=yes`. The provider setting `searches` declares hosted search support for native and translated requests on its Messages and Responses endpoints. A model pinned to Chat stays on Chat. `search=no` removes the declaration.

`auto` and automatic retries after a primary service hits its limit use only the recognized endpoints in the table. To use a relay for another model's searches, explicitly select `provider:work`, one of its models or a group that includes it. You can also name it as a fallback.

In the provider picker, automatic search providers appear first, followed by relays and coding plans that require explicit selection. Providers of equal priority keep their configured order. When a selected provider has both a recognized endpoint and a declared relay, the gateway prefers the recognized endpoint if it is ready. A cooldown on that endpoint never makes the relay eligible for `auto`.

To choose the primary model automatically within one provider, select **provider ID · Automatic** or use `--web-search provider:work`. A bare provider ID also works unless it names a search API or a reserved setting. For example, `deepseek` uses the dedicated search API and `provider:deepseek` uses the configured provider. The setting follows provider renames.

For a named provider, model or group, choose **Add fallback…** to set up to eight alternatives in priority order. Both MCP and managed Codex searches use this list. The following command replaces `searcher_then` with two entries.

```sh
crabforge-cli mcp-router --web-search work/mini --search-then group/research --search-then provider:backup
```

The gateway skips unavailable and unauthorized entries. It tries the next entry after a failure, including a reply without evidence of a search. A completed search by a named service with no matching sources ends the query. Changes to the active list or a selected group invalidate pending searches. `auto`, `off` and external API plans preserve the list without using it. Use `--search-then none` to clear it.

If the primary service runs out of quota or credit or reaches its rate limit, the gateway tries the named alternatives first. If none succeeds, it can send the query to up to two other authorized providers, skipping those already tried and those in cooldown. This also applies when the list is empty. A gateway key budget, a local queue limit or a refusal from a backup alone cannot trigger this extension. Use the key's model and account grants to limit which providers can receive a query.

Select `provider/model` or `group/name` explicitly for a compatible relay. Discovery respects manual picks in nested groups and prefers a protocol with a ready member. Group fallbacks must accept that native format. Model permissions, request masking, queues, token accounting and budgets apply. Provider support can vary by plan and model revision. A plain answer without search evidence is rejected.

For both MCP and direct requests, the gateway adapts search options separately for each destination. Ark receives `web_search` and the approximate city, region and country when supplied. It omits the timezone and retains only `reasoning.encrypted_content` in `include`. OpenRouter Chat converts `web_search_options` and web search tools into a single `web` plugin, preserving existing plugin settings. A fallback to another service receives its own options from the original request. For Messages and Responses, MCP lists links cited in the answer before additional results.

To use a coding plan's search allowance over MCP, select its `provider/model` or `provider:ID`. A provider-only selection uses the first visible, permitted plan model when there is no eligible native search model. MCP `auto` excludes these plan services. The gateway uses the provider credential and applies the selected model's grants, budgets and account queue. A search service's HTTP 429 with `Retry-After` pauses searches on that credential and service for up to 24 hours. Other credentials and chat requests remain available.

| Plan | Search service |
| --- | --- |
| Kimi Code | International and mainland China accounts use `/coding/v1/search` on their respective hosts. |
| GLM Coding Plan | Zhipu and Z.ai use `web_search_prime`. The Chat base must end in `/api/coding/paas/v4` on `open.bigmodel.cn` or `api.z.ai`. The selected model must use the same origin. The shared Anthropic base alone cannot identify a plan. |

Each GLM search opens a separate MCP session. Initialization, notification and tool call share one concurrency slot. If the server assigns a session ID, the gateway also attempts to close the session. Each HTTP exchange counts toward the account's RPM limit. Session management does not count as a search retry. The gateway rechecks permissions before sending the query.

To use dedicated APIs, choose a service in **Network settings**. **Merge results with…** adds a service to the last parallel search. **Add fallback…** starts a new step. The equivalent CLI setting `--web-search 'brave+exa,tavily'` searches Brave and Exa together and tries Tavily if neither returns an eligible source. Each service can appear once. Up to three services run concurrently per call and eight API exchanges across calls. Each exchange has a 30-second deadline and a 2 MiB reply limit.

For an enabled Tavily entry, **Providers → Accounts and balances → Tavily**, `crabforge-cli provider usage search:tavily` and `crabforge-cli quota` read [Tavily usage](https://docs.tavily.com/documentation/api-reference/endpoint/usage). Credentials are numbered in their configured order after removing duplicates. Each entry reports the key’s allowance and its account’s plan and pay-as-you-go usage when provided. Keys on the same account may show the same account totals. An unavailable key leaves other readings intact. Usage checks have a shared 15-second deadline and run up to four requests at a time. These local checks do not change search order or cooldowns.

To combine providers and APIs, choose `auto`, a provider, a model or a group, then set **Additional search APIs**. Providers go first by default. Enable **Try search APIs first** to reverse the order. The following command tries Brave and Exa together, then Tavily. If the API plan fails or is unavailable, it tries `work/mini` and its configured alternatives.

```sh
crabforge-cli mcp-router --web-search work/mini --search-api-plan 'brave+exa,tavily' --search-first api
```

`--search-first provider` completes provider retries before trying the APIs. A successful stage ends the query even when it finds no matching pages. Changing the active plan, order or service preferences invalidates pending searches. `--search-api-plan none` clears the extra plan. `--web-search off` and API-only selections keep `search_api_plan` and `search_first` saved but inactive. Installing API keys alone never enables this combination. API calls require the search tool grant and can serve MCP keys without model access.

| Service IDs | Gateway environment |
| --- | --- |
| `brave`, `tavily`, `exa`, `firecrawl`, `deepseek`, `ollama`, `volcengine`, `wsa`, `tinyfish`, `jina` | Set `CRABFORGE_<ID>_API_KEY` using the uppercase ID, such as `CRABFORGE_BRAVE_API_KEY`. `volcengine` uses Doubao Search and `wsa` uses Tencent Cloud Yuanbao Search. |
| `you`, `contextdev` | You.com and Context.dev also accept keyless queries. Set `CRABFORGE_YOU_API_KEY` or `CRABFORGE_CONTEXTDEV_API_KEY` to use an account. |
| `searxng` | Set `CRABFORGE_SEARXNG_URL` to the base URL of a SearXNG instance with JSON search enabled. `CRABFORGE_SEARXNG_API_KEY` is optional. |

Restart the gateway after changing its environment. One variable accepts up to 32 distinct keys separated by commas, semicolons or whitespace. Calls rotate through keys by default. An explicit authentication, quota or rate-limit refusal moves that key behind available keys and tries the next one. A timeout or transport failure ends that service's attempt. API redirects are rejected.

If a search API returns HTTP 429 with a positive `Retry-After`, the gateway skips that credential for the indicated interval, capped at 24 hours. The pause applies to both MCP and Codex searches, including queued calls and single-key services. Other keys and configured fallback stages remain eligible. A skipped credential creates no upstream attempt in the usage log.

In **Network settings**, drag a service onto another service or use the up arrow to move it earlier. On a touch screen, press and hold before dragging. Each stage keeps the same number of parallel services. Select a service chip to pause or resume it and use the menu beside its environment variable to change key selection.

`crabforge-cli mcp-router --search-api exa=order --search-api exa=off` sets listed order and pauses Exa. `--search-api exa=on` restores its place in the plan. `--search-api exa=rotate` restores rotation. Both modes defer recently refused keys. `search_apis` stores these preferences separately from the plan and contains no key values. If neither a provider nor an API is available to the caller, the web search server disappears from the MCP directory.

Each service returns up to `count` matching pages. A parallel search interleaves sources by rank in configured order and removes duplicates across schemes, fragments and trailing slashes. It returns at most twice `count`, capped at 20. A successful service can supply results even when another fails.

With `images: true`, Brave, Tavily, Firecrawl and SearXNG return original image links. Domain filters apply to the image host. Results without an original image URL are skipped.

API searches and page reads check global key budgets, caller and issuer concurrency, and conversation limits for identified sessions. Each submitted search exchange records the service, status, duration and a keyed credential fingerprint when available. Parallel calls to the first set of services count as initial attempts. Key rotation and subsequent fallback attempts count as retries. All attempts share one request ID and settle as one tool call. Queries, page URLs and credentials stay out of the usage log. These operations use no model tokens. Vendor service fees are separate.

Use `crabforge:web-search` for both tools or `crabforge:web-search/web_search` and `crabforge:web-search/web_fetch` individually. The endpoint accepts JSON-RPC messages up to 1 MiB. Send the `mcp-session-id` returned by `initialize` with calls and cancellation notifications to distinguish clients using the same key.

| Tool | Arguments and limits |
| --- | --- |
| `web_search` | Supply `query` and optionally `count` (1–20, default 6). `allowed_domains` and `blocked_domains` accept up to 20 sites each. Domain filters return matching source links and snippets. Support for `recency_days`, `images` and `search_context_size` depends on the backend. The deadline is 120 seconds. |
| `web_fetch` | Supply `url`, optionally `offset` and `max_chars`. Reads start at character zero and return 20,000 characters by default, up to 100,000. Follow the next offset in the result. HTML becomes Markdown with absolute links. Each gateway allows two page reads at once, up to 5 MiB and 30 seconds each. |

Page reads use a direct connection and check public addresses at every redirect. Gateway credentials and client cookies stay out of the page request. With request masking enabled, the gateway rejects URLs containing recognized sensitive text.

### Image recognition over MCP

`/mcp/crabforge/vision` and `/mcp/magpie/vision` expose `analyze_image`. Set **Network settings → MCP image recognition** or use `crabforge-cli mcp-router on --vision auto`. The default `auto` picks a visible HTTP conversation route that advertises image input. It prefers a ready model, honoring manual picks in nested groups. If every eligible model is cooling down, the tool remains listed and reports the rate limit. Use `--vision provider/model` or `--vision group/name` to select a route explicitly, including a relay with missing modality metadata. `--vision off` disables analysis. The built-in directory omits the server when the caller has no eligible route.

The required `image` argument accepts an HTTP(S) URL or a base64 image data URL. An optional `prompt` asks a specific question. Without one the model describes the image and transcribes visible text. The gateway passes remote URLs to the model. Only the local owner can supply an absolute file path, a local `file:` URL or `~/` path. The gateway checks the image signature and sends the file as an inline image. Browser and peer requests are excluded.

Use `crabforge:vision` or `crabforge:vision/analyze_image` in an MCP allowlist. The caller also needs permission for the selected model or group. Normal routing, provider queues, key budgets, usage accounting and request masking apply. The gateway checks the saved policy before submission and again before returning the answer. Each gateway allows two image analyses at once. Requests are limited to 32 MiB, local files to 20 MiB, prompts to 64 KiB and model replies to 2 MiB. The analysis deadline is 120 seconds.

Masking covers the prompt and remote URL. The gateway validates inline base64 in blocks and preserves its bytes. It does not redact text inside pixels. Use the `mcp-session-id` from initialization for cancellation when clients share a key.

### Image and video generation over MCP

Enable **MCP image and video generation** in **Network settings** and connect to `/mcp/crabforge/image` or `/mcp/magpie/image`. `crabforge-cli mcp-router on --image-gen auto --video-gen auto` selects available routes automatically. Each option also accepts a qualified model or group ID. `--video-gen off` disables video. `--image-gen off` disables the entire generation server. Image recognition has its own switch.

`tools/list` shows the tools and models available to the caller. Each model menu lists up to 40 choices as an enum. Larger catalogs accept a string. `magpie/media_model` and `crabforge/media_model` resolve a `tool` and optional `model` without starting a job. A bare model ID must be unambiguous. If a configured default is inaccessible, select an authorized model explicitly.

| Tool | Arguments |
| --- | --- |
| `generate_image` | Supply `prompt` and optionally `model`, `size`, `n` (1–4), `quality`, `complexity`, `background` and `resolution`. Add `reference_images` to edit images. |
| `generate_video` | Supply `prompt` and optionally `model`, `size`, `seconds` (1–15), `image` for the first frame and `reference_images`. |
| `generation_result` | Pass the pending job's `id`. Each call waits up to 20 seconds and returns the current result without submitting another generation. |

Options depend on the selected provider. Use public HTTP(S) references or base64 image data URLs. Only the local owner can supply file paths. Each local file may contain up to 20 MiB. The request limit is 32 MiB. The server rejects browser and peer requests. Personal subscription profiles are excluded from generation.

Grant the selected model or group and `crabforge:image`, or grant individual tools such as `crabforge:image/generate_image` and `crabforge:image/generation_result`. The gateway applies request masking, account queues and key budgets. It records token usage when reported by the provider. A timeout, transport failure or malformed success response after submission stops the job to avoid duplicate charges.

With result access, a job still running after 20 seconds returns its ID in `_meta["usemagpie.ai/pending"]`. Otherwise the original request waits for completion. Jobs have a 15-minute deadline. `_meta["usemagpie.ai/files"]` lists download URLs. Resolve relative paths against the gateway and use the original gateway credential. The gateway includes up to 5 MiB of images inline and keeps temporary files for up to one hour. Restarting the gateway or reaching the 128-job or 256 MiB storage limit can remove older results sooner.

### Shared memory over MCP

`GET /v1/crabforge/mcp/builtins` and `GET /v1/magpie/mcp` return an object with a `servers` array. Each visible entry gives its `name`, `title` and `path`. The memory server accepts JSON-RPC POST requests at `/mcp/crabforge/memory` and `/mcp/magpie/memory`. It uses the same local store as `crabforge-cli mcp memory`. The `signedIn` array is empty on eligible connections because the gateway has no managed MCP sign-ins.

The owner can use memory on loopback. For a permanent named key, enable **Allow reading and writing shared memory via MCP** locally or run `crabforge-cli gateway-key memory <id> on`. An MCP allowlist still applies. `crabforge:memory` grants all four tools. To replace the allowlist with just context and search, run `crabforge-cli gateway-key mcp <id> crabforge:memory/memory_context crabforge:memory/memory_search`. The names `magpie-memory` and `crabforge-memory` are accepted for new grants when no library entry has that name. Use the colon form to select the built-in server unambiguously.

The permission defaults to off for named keys, including on loopback. Browser requests, peer tunnels, read-only and temporary keys cannot use the memory server. Conversion to read-only clears the permission. The gateway checks authorization again before committing a write and returning the result. Memory calls time out after 30 seconds. Cancellation interrupts lock waits and scans. A write that has already committed remains in the store.

| Tool | Behavior |
| --- | --- |
| `memory_context` | Reports active global, agent and project scopes. `initialize` can identify the agent with `clientInfo.name`. Reuse the returned `Mcp-Session-Id` on calls. |
| `memory_search` | Returns active entries in scope. Optional filters include `query`, `scope`, `kind`, `tags` and `limit` (1–50, default 10). |
| `memory_save` | Saves one fact or preference. Repeating identical text in the same scope and kind reuses the entry. Supply `id` to update an agent-created entry. |
| `memory_forget` | Archives an entry in scope by `id`. Archived entries disappear from searches. |

For owner requests, `X-Crabforge-Cwd` or the file URIs in `_meta["crabforge/roots"]` identify the project. A named key supplies a repository ID such as `github.com/org/repo` in `X-Crabforge-Memory-Project-Key`. Folder-only IDs beginning with `dir:` are isolated by key. Named callers cannot ask the gateway to inspect local folders. `X-Crabforge-Mcp-Client` identifies the agent. The corresponding `X-Magpie-` headers and `magpie/` metadata keys are accepted. Global entries are shared across authorized callers. Agent and repository identifiers select a scope and do not authenticate a client.

### Local settings over MCP

Run `crabforge-cli mcp settings` as a local stdio server. For HTTP, enable the MCP router and use the owner key on `/mcp/crabforge/settings` or `/mcp/magpie/settings` over loopback. The HTTP endpoint rejects browsers, named keys, LAN connections and peer tunnels. Requests are limited to 1 MiB. HTTP calls time out after 30 seconds. Cancelling a queued edit stops it from writing when the lock becomes available.

| Tool | Use |
| --- | --- |
| `get_config` | Inspect provider counts, routing groups and local clients. Each connected client lists its editable fields. Credentials, sign-in details, native files and endpoint URLs are excluded. |
| `list_models` | Search conversational model IDs and names with `query`. Every word must match, ignoring case. `limit` defaults to 100 and caps at 500. `more` counts additional matches. |
| `list_settings` | Filter keys by substring with `query`. Each row reports the type, current value, default and `writable` flag. |
| `set_setting` | Pass a `key` and a typed JSON `value`. A `null` value resets the preference. The result reports `previous`, `value`, `changed` and `restart`. |
| `set_agent_model` | Supply `agent`, `value` and optionally `field` (`model` by default). Select an ID present in both `list_models` and the client's menu. Restart the client when `restart` is true. |

Writable preferences are `vision`, `imageGen`, `videoGen`, `searcher`, `searcherThen`, `searchApiPlan`, `searchFirst`, `searchCount`, `groupFirstToken`, `groupPatience` and `classifyTimeout`. Vision, generation and search use the saved choices on the next request. HTTP applies routing defaults to the serving gateway. Restart a separately running gateway after changing routing defaults over stdio or if `restart` is true.

Model selection requires a fixed gateway port and an existing Crabforge configuration for Codex, Claude Code, OpenCode, Antigravity CLI, Antigravity desktop, Gemini CLI, Grok Build or Qwen Code. The client keeps its existing model list. For Codex, Claude Code, Grok Build and both Antigravity clients, `field` can be `effort` when `get_config` offers it. Claude Code respects settings that disable thinking and model-specific limits. Antigravity desktop updates both settings files together. The `agy` and `gemini` selections apply to their respective `--saved` launches.

For a connected `agy` client, call `set_agent_model` with `{"agent":"agy","field":"subagent","value":"group/review"}` to change the gateway route. Use `"value":""` to clear it. The local owner HTTP endpoint publishes the change before replying with `restart: false`. Changes saved through stdio or the CLI reach the gateway on its next catalog refresh.

### Local sessions over MCP

Select the agents whose conversations local MCP clients can read in **Network settings**. The `mcp_session_agents` list starts empty. `crabforge-cli mcp-router on --sessions claude,codex` replaces the list and enables the HTTP router. Supported IDs are `claude`, `codex`, `grok`, `omp` and `pi`. Use `crabforge-cli mcp-router --sessions none` to clear the list. The desktop session browser and memory distillation have separate controls.

`/mcp/crabforge/sessions` and `/mcp/magpie/sessions` require the local owner key over loopback. Named keys, browser requests and tunnels cannot access the server. The built-in directory lists it only while at least one agent is enabled. `crabforge-cli mcp sessions` uses the same list over stdio, independently of the HTTP switch. Both transports check the saved selection again before returning a tool result.

| Tool | Arguments and results |
| --- | --- |
| `search_sessions` | `query` matches every word within a single message, tool call or result. Double quotes group adjacent words. Optional `agent` and `days` restrict the search. Returns the newest sessions first. `limit` defaults to 10 and allows up to 50. |
| `read_session` | Pass `session` as the `agent:id` returned by search and copy the corresponding `profile`. `find` shows a matching message with up to three earlier messages. An explicit zero-based `from` takes precedence. `max_chars` accepts 1,000–100,000 and defaults to 20,000. `full=true` lifts the usual 8,000-character message and 400-character tool previews within that page. |

Search keeps the newest copy of each session per agent and profile, even when only an older copy matches the query. `profile` is an opaque 24-digit hexadecimal identifier. A read without it fails if multiple profiles contain the same session ID. Search skips the current session when the client supplies a session header or stdio inherits `CODEX_THREAD_ID` or `CLAUDE_CODE_SESSION_ID`.

`search_sessions` scans all selected profiles in modification-time order. `read_session` stops at the newest matching copy in each profile. It checks other profiles for the same session ID unless a profile was specified. For Grok, it checks matching folder names across projects and verifies the ID in `summary.json` before reading messages.

The gateway holds up to two batches of 8,192 paths. On later passes it skips subdirectories known to have no remaining logs. This information lasts for one scan. The gateway tracks up to 32,768 session identities in memory. Larger searches move completed batches of 16-byte digests to an anonymous temporary file that closes when the search ends. The file contains no session names, paths or messages.

`read_session` builds the requested page as it decodes visible messages. With `find`, a match in a user or assistant message takes precedence over a tool match. The gateway checks the log through the end before returning the page, so a conflicting Codex session header later in the file invalidates the read. For Pi and Oh My Pi, the gateway resolves the active branch first, then reads the selected records on demand. It verifies each record against its digest from the first pass.

The gateway accepts two simultaneous session scans, with a 30-second deadline and a 1 MiB request limit. Each log is limited to 16 MiB after decompression. Search reports skipped unreadable or oversized logs. The tools mask recognized sensitive text and common credential fields in structured tool arguments. Conversation text and tool output may still contain private information.

### Distilling memories from a local session

`crabforge-cli memory distill <agent> <session-id>` previews up to 24,000 characters of user messages locally. For `--profile`, use the local profile path from `crabforge-cli sessions`. Claude Code and Codex default to the primary profile. If several Pi or Oh My Pi profiles contain the same session ID, specify the profile. Only the newest copy in that profile is eligible, even if it has no user messages left.

To send the reviewed messages to a model, repeat the command with `--model <route>` and `--revision <preview-revision>`. Crabforge checks the revision before submission and again before saving candidates. Preview the session again if the messages, profile or project change.

Claude Code previews include only user messages from the selected conversation. A conflicting Codex session header or subagent marker stops distillation even after the preview fills. Pi and Oh My Pi include only original user messages retained on the active branch. Duplicate role or branch fields invalidate the log. Grok joins user message chunks by turn and skips client-generated events.

The session list looks for titles in the first 512 KiB of each log. If you know the session ID, you can preview a conversation whose first user message follows a longer series of tool results. The gateway reads the working directory from records verified to belong to the selected session.

In the memory library, press Enter or select the search icon to apply a query. You can edit the search box while paging through the current results. If an edit removes the last item on a page, the library returns to the last available page. To review candidates from the CLI, run `crabforge-cli memory search --status candidate --limit 50 --offset 0`. Increase the offset by 50 for the next page.

### Automatic distillation and nightly cleanup

Both schedules default to off and run while the gateway is running. Choose a model that can receive the relevant conversation text or saved notes.

- `crabforge-cli memory distillation enable <route> --days 7` starts hourly distillation. The initial cutoff is seven days before setup. Other choices are 30, 90 or 365 days, or `-1` for no cutoff. Each run considers the 400 most recent sessions, skips sessions updated in the last 30 minutes and requires at least two user messages. The gateway records each attempt before submission so the hourly limit of 30 attempts survives a restart. New memories await review as candidates.
- `crabforge-cli memory tidy enable <route>` schedules cleanup at 03:00 local time. Each batch contains up to 120 notes from one scope. The gateway skips deleted or edited notes when building the request and checks revisions again before applying changes. If a note has no `updated` date, both checks include the file modification time. Handwritten and pinned notes can serve as merge targets and retain their original content. Unpinned inferred candidates awaiting review for more than 30 days are archived.
- Replace `enable <route>` and its arguments with `status` to inspect a schedule or `disable` to turn it off. Disabling a schedule stops subsequent batches and discards pending model replies. The gateway can resume a cleanup or undo that had already started writing when it shut down.
- `crabforge-cli memory tidy undo` reverses the most recent cleanup while preserving subsequent edits. For notes without an `updated` date, new cleanup journals also preserve the original file modification time. Undo restores that time with the text so the note keeps its original age. Older journals can restore only the information they recorded.

In **Client connections → Local sessions → Automatic memory extraction**, the latest report shows when the run started, how many attempts it reserved, how many sessions the model reviewed and how many new candidates were saved. Interrupted requests can leave more attempts than reviewed sessions. **Review candidate memories** opens all pending candidates, including those from earlier runs.

Shortening the lookback excludes older logs from the scan. Crabforge uses any remaining space in the 400-session window to retain the most recent earlier completions. Widening the lookback skips those sessions if their modification times still match.

Crabforge checks the session again after starting the model gateway or waiting for another process to release the schedule lock. It verifies the source once more after checking for duplicate notes and before saving. A newer copy must complete its own 30-minute quiet period, even if the user messages are unchanged. You can disable either schedule while it waits for the memory store. Re-enabling the same route starts a new schedule. Pending results from the previous run stay discarded.

### User instructions

`crabforge-cli user-instructions <agent>` returns the file path, managed text, memory digest and revision. Use `claude` for `CLAUDE.md`, `codex` for `AGENTS.override.md` when present or `AGENTS.md` otherwise, and `agy` or `antigravity` for `~/.gemini/config/GEMINI.md`. Claude Code and Codex respect `CLAUDE_CONFIG_DIR` and `CODEX_HOME`.

| Client ID | Default user file | Directory override |
| --- | --- | --- |
| `dsh` | `~/.dsh/AGENTS.md` | `DSH_HOME` |
| `grok` | `~/.grok/AGENTS.md` | `GROK_HOME` |
| `omp` | `~/.omp/agent/AGENTS.md` | `PI_CONFIG_DIR` replaces `.omp` |
| `opencode` | `~/.config/opencode/AGENTS.md` | `OPENCODE_CONFIG_DIR`, then `$XDG_CONFIG_HOME/opencode` |
| `pi` | `~/.pi/agent/AGENTS.md` | `PI_CODING_AGENT_DIR` |
| `qoder` | `~/.qoder/AGENTS.md` | `QODER_CONFIG_DIR` |
| `qoder-cn` | `~/.qoder-cn/AGENTS.md` | `QODERCN_CONFIG_DIR` |
| `qwen` | `~/.qwen/QWEN.md` | `QWEN_HOME` |

Pi uses the first existing file in this order — `AGENTS.override.md`, `AGENTS.md`, `AGENTS.MD`, `CLAUDE.md`, `CLAUDE.MD`. Creating a global OpenCode `AGENTS.md` takes precedence over the [Claude fallback](https://opencode.ai/docs/instructions/#claudemd-fallback). Crabforge edits OpenCode's own file.

Qwen Code and Qoder use the first nonempty name in the user profile's `settings.json` under `context.fileName`, which accepts a string or a list. The editor accepts relative `.md`, `.markdown` and `.txt` paths within that profile. A change to the selected file invalidates the publication preview.

Use `--from instructions.md` to replace the managed block, `--clear` to remove it or `--restore` to recover the previous matching version of the file. Pass `--revision <revision>` from a previous read to reject intervening edits. Crabforge retains up to 16 previous versions per file. User-written content and the memory digest have separate boundaries.

Open **User instructions → Instruction sets** to save reusable Markdown. Choose the recipients for each set, turn it on and arrange the sets in reading order. The `default` set always comes first. **Client additions** appends private text for the current target. Choose **Preview → Publish instructions** to replace the managed instructions for that target. An empty preview keeps the current file intact.

```sh
crabforge-cli instruction-sets list
crabforge-cli instruction-sets save review --name Review --from review.md --enable --agent agy --agent codex --revision <library-revision>
crabforge-cli instruction-sets extra agy --from local.md --revision <new-library-revision>
crabforge-cli instruction-sets publish agy
crabforge-cli instruction-sets publish agy --apply --revision <preview-revision>
```

Each library edit returns a fresh `revision`. `save` takes the complete recipient list and enabled state. Use `move <id> up|down` to reorder or `remove <id>` to delete a set, passing `--revision` from the latest library view. To clear the default set or a client addition, save an empty file. A publication preview covers both the library and the target file. If either changes, preview again. The complete native file must fit within 256 KiB.

Choose **Link a Markdown file** or pass `--link` with the full path to a local UTF-8 file. Linked sources for one publication can total up to 256 KiB. Crabforge reads the source at preview and publication time. If the composed text changes between those steps, review a fresh preview. Definition sync skips linked sets, including their paths and contents.

```sh
crabforge-cli instruction-sets save team --name Team --link /home/me/team.md --enable --agent agy --revision <library-revision>
crabforge-cli instruction-sets publish agy
crabforge-cli instruction-sets publish agy --apply --follow --revision <preview-revision>
crabforge-cli instruction-sets list
crabforge-cli instruction-sets stop-following agy --revision <library-revision>
```

`--follow` enables updates for this client. The running gateway checks once a minute and leaves the published text in place if a source is missing or invalid. Changing the selected definitions, the target path or the managed text stops automatic updates. Handwritten text outside the block is preserved. `stop-following` uses the revision from `list` and keeps the last publication. Antigravity and `agy` share this setting.

`crabforge-cli import-backup-instructions backup.bin --agent agy` previews instructions from an encrypted backup. For Magpie backups with individual switches, Crabforge places the enabled default set first, follows the saved order of the other sets enabled for this client and appends its own additions. A client with no applicable text and no assigned sets keeps its existing instructions. Older backups use the active set. Use `--set <id>` to choose a single set explicitly. Review `selected_sets` and `text` before adding `--apply`. Replacing an existing managed block requires its `--revision`.

### Publishing memory to client instructions

Run `crabforge-cli memory context --agent codex` to preview the global digest and Codex's own notes. Use `claude` for Claude Code and `agy` for the file shared by Antigravity and its CLI. The two Antigravity clients share one daily schedule and can both read global and `agy` notes published here. Only active memories appear. Global notes have a 4,000-character budget and each agent has another 1,000 characters. `crabforge-cli memory digest <folder>` previews a separate project digest with a 1,500-character budget. Pinned notes come first. If a note cannot fit in full, the gateway continues looking for shorter notes.

Use **User instructions → Publish memory daily** or `crabforge-cli memory agent-instructions codex --auto-publish` to opt in for one client. The gateway checks hourly and refreshes the digest after 24 hours. To publish immediately, use `--publish`. To stop daily updates, use `--stop-auto-publish`.

When multiple targets are due, the gateway reads the memory store once and builds separate digests. It preserves edits outside the managed block. If the target file changes location or someone edits the block, review that client's instructions before publishing again. Other targets can still update.

## Local gateway queries

These authenticated GET requests require a loopback connection to the gateway. The owner can use every query. Named keys can read filtered quotas only when explicitly enabled with `gateway-key quotas <id> on`. Peer tunnels cannot read the directory or session routes. Each path also accepts `/v1/magpie/` as its prefix. Responses use `Cache-Control: no-store`.

| Path | Result |
| --- | --- |
| `/v1/crabforge/accounts` | Provider IDs, registered plugin account IDs, API key fingerprints and available pins. `on` describes configuration and `connected` reflects the last available plugin reading. |
| `/v1/crabforge/accounts?provider=work&models=1` | Upstream model IDs for one provider. `models=full` returns the corresponding `/v1/models` entries. Unavailable plugin readings yield an empty model list. |
| `/v1/crabforge/quotas` | Remaining and used percentages, reset times, balance information and model scope when reported. The `provider` filter is optional. Omitted windows indicate missing readings. |
| `/v1/crabforge/route?session=review` | The latest retained request for that session. `route` is null before a matching dispatch. `seq` identifies the current state. |

`kept=1` on account and quota queries restricts lookups to unexpired readings. Live lookups may start local adapters or contact supported usage endpoints. Two directory queries can run at once. Each has a 30-second deadline and an 8 MiB response limit.

`crabforge-cli accounts --provider <id> --models full` and `crabforge-cli quota --json` read the directory without starting a listener. For identifiable API keys and plugin accounts, `lastServedAt` records the last successfully completed reply. `last` marks the most recently served identity in the retained index. The live index holds up to 4,096 identities for 30 days. With `usage_history` enabled, the writer saves keyed identities and timestamps in `usage/served.json`. The CLI can recover only saved timestamps.

Send a returned `pin` as `X-Crabforge-Account` or `X-Magpie-Account`. A direct model request also accepts the ID alone. Groups accept an ID that identifies one provider among the current members. Use `provider/id` for duplicate IDs. Percent encoding is accepted. The gateway consumes the header locally and excludes other providers and accounts. Disabled accounts, exhausted windows, excluded models and conflicting strict bindings remain unavailable. API key rotation invalidates the old fingerprint. Built-in subscriptions without a selectable account ID have no pin.

Set `X-Crabforge-Session` or `X-Magpie-Session` on inference requests. Use a unique printable ASCII ID of at most 128 bytes per conversation. Recognized native client headers also work. For long polling, append `&after=<seq>&wait=<seconds>` with a wait of up to 60 seconds. The gateway allows 16 outstanding waits. The reply includes the requested model, canonical group, matching top-level rule index (zero-based), selected effort and ordered `tries`. `done` marks completion, `status` keeps the HTTP status and `served` identifies a successful model. `body_error` distinguishes a cancelled, failed or incomplete observed reply after HTTP headers arrived. The query reads the bounded live history and requires no disk recording.

## Streaming and retries

For a streaming group request, a positive `--first-content` value in seconds covers sending the upstream API request and waiting for meaningful server-sent events (SSE). The deadline applies when a compatible alternate branch remains. `0` inherits the enclosing setting and `-1` disables the deadline. The global default is disabled. The last eligible candidate keeps the ordinary transport limits.

Comments, role announcements and empty deltas do not end the wait. Text, supported reasoning or tool events, explicit terminal events and upstream errors release the buffered bytes in order. A timeout records HTTP 504. A broken stream before the first qualifying event can move to another candidate. The gateway buffers up to 8 MiB of prelude and the parser limits individual SSE data frames to 2 MiB. Once output has been delivered, a later stream error ends the response.

`--patience` controls additional rounds for transient API failures. A group's `0` inherits its enclosing setting, `-1` disables retries and a positive value specifies seconds up to 240. The global default is `-1`. Setting the global value to `0` selects sixty seconds.

Each candidate waits for its positive `Retry-After` value in seconds or until the specified HTTP date. A delay beyond the remaining budget removes the candidate from this retry cycle. Without a usable positive delay, transient errors including HTTP 429 use intervals of 2, 4, 8, 16 and then 30 seconds, up to twelve rounds. The gateway excludes recognized credit, billing and queued-request errors. It also declines automatic retries when it cannot inspect the complete error within its bounded read. Only the pending model request is retried. Completed Harness tool results stay in the request.

An ordinary API HTTP 429 with a positive `Retry-After` delay or future HTTP date pauses that provider and model. Overlapping windows retain the later deadline. When every eligible member is cooling down, the gateway returns HTTP 429 and the earliest remaining wait. Compatible catalog refreshes preserve cooldowns for retained models. Subscription adapters have [separate submission and retry semantics](subscription-plugins.md#executable-protocol-v1).

## Request masking

`gateway-key redact <id> follow` applies the gateway setting. `on` forces masking and `off` disables it for the selected key. An issuer’s `on` applies to every child. Its `off` applies only to the issuer. Omit the mode to inspect the saved key policy. `GET /v1/crabforge/limit` includes the inherited `redact` mode and effective `masking` flag. Key changes apply to new requests without a gateway restart.

`redact_requests` replaces recognized sensitive strings in JSON values with `[REDACTED]`. Detection covers common key formats, bearer tokens, private key blocks, email addresses and selected fields such as `password`, `api_key` and `client_secret`. The top-level routing model is preserved. The setting rejects multipart uploads. It does not scan arbitrary binary data, header values or files opened independently by a client or adapter.

`restore_redactions` requires `redact_requests`. Supported generation requests receive deterministic HMAC tags scoped to the gateway key, client and available session ID. Only values present in the current request enter its in-memory replacement table. The table holds up to 4,096 distinct values. The masked request must fit the 8 MiB body limit.

Successful uncompressed replies support restoration in recognized generated text and tool inputs, including JSON, SSE and newline-delimited JSON. An echoed tag can therefore reach a client tool as its original value. Headers, error replies, metadata and signatures remain untouched. Fragmented tags are tracked separately for parallel outputs. A pending batch flushes at 128 frames or 256 KiB. Oversized JSON or streaming frames pass through without further restoration. Restored secret bytes are limited to 8 MiB per reply.

## Usage and prices

**Routes** holds active attempts and up to 128 completed attempts in memory. Each attempt has its own `id`. Fallback attempts share the first attempt's `request_id`. Search for `#` followed by that number, or select an attempt to inspect its request. The graph shows up to four distinct client and provider paths on wide layouts and one on narrow layouts. The list retains repeated attempts, including retries with the same provider.

Follow the dashed lines from the client and requested model through Crabforge to the provider, upstream model and account when available. A paper plane marks dispatch. The crab icon lifts and tilts as a request passes through the gateway, then tilts the other way when a reply returns. A check and a returning message mark a completed 2xx response with no body error. A stream can still fail after HTTP 200. Waiting, cancelled, incomplete and failed attempts receive no success mark. Flight durations are illustrative. With reduced motion enabled the graph keeps the same status and measurements without moving icons.

Clearing a search or widening the window restores each path at its current status. A pending request waits for its reply without repeating the dispatch animation. A response received while the path was hidden appears with its final status and measurements, without replaying the animation.

Provider cards show the attempt's reported elapsed time and available input and output token counts, time to first token and tokens per second. Final `elapsed_ms` includes response completion. Missing measurements are omitted. The usage summary below the graph covers the full filter or selected request.

Each attempt shows its queue time, requested service tier, any change to the tier sent upstream, the reported tier and the upstream stop reason when available. Search accepts tier and stop codes. In a session route, `tier_asked` belongs to the request. Each entry in `tries` reports `tier`, `tier_served` and `upstream_stop`.

**Usage breakdown** groups reported counts by client session, provider and plugin account, or upstream model. The scope follows the filter or selected request. The cache percentage divides cache reads by reported input. A single measured attempt with a known context size shows the fraction occupied by reported input. Counts come from recognized JSON bodies up to 512 KiB and SSE usage events. A client disconnect can leave partial counts. Missing measurements are excluded. The gateway does not request additional usage events.

Catalog refreshes store supported metadata in the provider’s `catalog_specs`. `/v1/models` publishes available `context_window`, `max_output_tokens`, `modalities` and `pricing`. Pricing uses decimal USD **per token** in `prompt`, `completion`, `input_cache_read` and `input_cache_write`. Configuration, CLI and desktop rates use USD **per million tokens**.

The gateway checks exact `model_prices`, the `provider/*` override, provider metadata, the bundled models.dev catalog, an exact manufacturer tariff and an explicit `model_same_as` manufacturer mapping in order. Supported Kimi Code plans use the corresponding Moonshot API model for the estimate. `model price ID` shows the effective rates, source, multiplier and available tiers, or `null` when unknown. `model prices` lists manual settings. `--clear` and `--reset` remove an override.

```sh
crabforge-cli model price "relay/*" 2,8,0.2,2.5,4
crabforge-cli model price relay/long 3,12,0.3,3.75,6 --tier 200k 6,18,0.6,7.5,12
crabforge-cli provider rates relay --rate 0.9 --windows rates.json
```

The five prices cover input, output, cache read, ordinary cache write and one-hour cache write. The fifth is optional. With named flags, only `--input` and `--output` are required. Cache read and ordinary write rates default to input. One-hour writes default to twice the input rate for Claude outside Copilot and to the ordinary write rate elsewhere. One-hour writes are included in the total write count and charged once.

`model_price_tiers` accepts up to 32 strictly increasing positive thresholds. The highest threshold strictly below the input count sets the rates for the entire attempt. Routing uses estimated input. Settlement uses reported input including cache operations. A free base rate with any paid tier does not qualify for permanent free-only membership.

`price_rate` multiplies the first matching `rate_windows` rate. The window file is a JSON array of up to 64 objects with `start` and `end` in UTC `HH:MM`, a numeric `rate`, optional `days` from Monday 1 through Sunday 7 and optional upstream `models`. The start is inclusive and the end exclusive. Overnight windows belong to their starting day. Admission, ranking and settlement use the same request timestamp. Discovery publishes base prices independently of temporary discounts.

With no custom windows, DeepSeek models on DeepSeek, Command Code and OpenCode Go use a factor of two on weekdays from 01:00 to 04:00 and 06:00 to 10:00 UTC. On Ollama Cloud, `deepseek-v4.1-flash` and `deepseek-v4-pro` use half price outside the weekday interval 12:00–18:00 UTC.

The gateway keeps the routed model ID for grouping and budgets. Recognized reply IDs appear as `served_model`, and a different model sets `swapped`. Known aliases and dated releases are treated as equivalent. For a swap, the gateway uses the price of the exact model reported by the same provider if available. A manual override on the routed model always takes precedence, including a zero rate. An unpriced alias can also use the exact reply ID's price.

Normalized input includes cache reads and writes. Reported reasoning is included in normalized output when the protocol counts it separately. Multiply each token class by its rate, sum the products and divide by 1,000,000. Missing prices, missing input or output and inconsistent cache totals produce no estimate. The displayed fraction counts priced measurements among reported measurements. Subscription fees and unconfigured contract discounts are excluded.

`model alias MODEL TARGET` sets an aggregation label across providers. Supply model names without provider prefixes. `model aliases` lists saved mappings and `model alias MODEL --reset` removes one. Matching normalizes vendor prefixes, case, separators and release dates. Chains are resolved and cycles rejected. Each attempt is priced before aggregation. Aliased rows with missing prices omit the combined cost. Request, route and CSV identifiers remain available in their original form.

### Upstream names and plan credits

Set **Model sent upstream** in the desktop model settings or use the CLI. `model upstream` is an alias for `model wire`.

```sh
crabforge-cli model wire 'relay/*' 'vendor/*'
crabforge-cli model wire relay/m vendor/m-preview
crabforge-cli model wire relay/m
crabforge-cli model wire relay/m --reset
crabforge-cli model wires
```

The provider field `upstream_names` maps catalog IDs to submission names. A provider default under `*` expands each `*` in its value to the original vendor ID. A model-specific rule takes precedence and expands each `*` to the local catalog ID. For a model listed as `daily` with vendor ID `vendor-model`, the default `relay/*` submits `relay/vendor-model`, while the same pattern on `daily` submits `relay/daily`. Clearing an entry restores inheritance. `provider/save` accepts the map. Backup import reads `settings.modelWires` and reports skipped providers and models.

The gateway applies the name separately to each outgoing HTTP Chat, Responses or Messages attempt, including Anthropic token counts and translated requests. Image requests keep the catalog ID. Catalogs, grants, routing, reasoning levels and budget selection use the original route. A queued request loses its reservation if a configuration change changes its effective submission name before dispatch.

`upstream_model` identifies the routed model. When a request uses another ID, `sent_model` records that ID and the session route exposes it as `tries[].wire`. A local adapter can report the submitted variant in its completion header. HTTP response headers cannot supply it. The gateway compares recognized `served_model` values with the submitted ID to determine `swapped`. A relay echoing its configured name retains the routed tariff.

`/v1/models` and individual model records expose `rate`, `rateWas` and `free` when a subscription rate or free status is known. `rateWas` is zero without a previous rate. Unreported rates on paid models remain absent. `usage.credit` on the upstream reply supplies the actual plan credits for an attempt. The last finite, nonnegative snapshot before completion wins, including zero. Missing values stay unknown. Credit amounts are independent of USD estimates, token counts and budget settlement.

### Local usage history

`usage_history` defaults to `false`. Stop the gateway to change **Gateway → Local usage history** or run `crabforge-cli usage on` or `usage off` before the next start. **Routes → Local usage history** can read saved data even when recording is disabled.

```sh
crabforge-cli usage today --by model
crabforge-cli usage 7d --by session
crabforge-cli usage 30d --by day
crabforge-cli usage all --csv > usage.csv
```

`today` is the default. `7d` and `30d` include today. `all` covers the retained 30-day interval. JSON reports accept `--by model|account|key|gateway-key|client|session|route|day|device`. `key` identifies the provider credential fingerprint and `gateway-key` identifies the client credential ID or `owner`. `model` identifies the answering or attempted upstream and `route` identifies the requested ID. Up to 4,096 distinct groups are reported individually. Additional groups contribute to `other` and the overall total.

Each CSV row represents one gateway dispatch attempt. `handed_on` indicates that a later attempt took over. Only the final attempt contributes to the request count and outcome. `retried` counts requests recovered by a later attempt. A protocol error after HTTP 200 contributes to failures. An interrupted client connection can leave partial usage. Measured, priced and swapped counts include every attempt with the corresponding data. Requests rejected before dispatch have no usage record.

JSONL and CSV distinguish `tier_asked` (client), `tier_sent` (submission) and `tier_served` (provider report). Claude's `speed` value of `fast` takes precedence over `service_tier`. ChatGPT's `auto` and `default` replies leave the reported tier unknown. Only configured remote gateways can override the sent tier or mark these replies ambiguous through `X-Magpie-Tier-Sent` and `X-Magpie-Tier-Unsaid`. `upstream_stop` preserves recognized protocol codes such as `tool_calls`, `end_turn`, `completed` and `MAX_TOKENS`. Missing and unrecognized values stay empty. These fields do not change tariff calculations.

Historical reports, CSV and self-service estimates use a snapshot of current prices with the original admission time. Renamed providers follow their saved aliases. Removed providers retain their original estimates. Budget settlement is independent of historical repricing.

CSV ends with `credits,sent_model,web_searches,page_reads` after `upstream_stop`. Older JSONL rows remain readable. `credited` counts attempts reporting credits, including those without token counts. A subtotal includes `credit_provider` and `credits` when all credit readings come from one provider. Use `--by model` or `--by account` to separate providers with different units.

`web_searches` and `page_reads` count hosted operations even when token usage is missing. Within a model round, the gateway takes the highest count for each operation across stream events, the complete message and cumulative usage. Managed page requests count on submission. All rounds of one managed attempt share a history row. Billing and historical repricing apply the context tier to each model round separately. Cancellation preserves usage already received. These counters store neither queries nor URLs.

Daily files under `usage/YYYY-MM-DD.jsonl` use the local date of the attempt. Rows include the provider, model, plugin account ID, timing, status and available token counts. HMAC-SHA256 fingerprints of session IDs, unrecognized client products and provider credentials use separate domains and retain 128 bits. Changing the gateway key changes these fingerprints. Prompt text, response bodies, raw credentials and raw session IDs are excluded. The live Routes view can still display session IDs.

Recording prunes files older than 30 local calendar days on startup and after a date change. Turning recording off leaves existing files in place. The writer accepts 256 queued jobs, up to 16 KiB per row and 32 MiB per day. Queue saturation and write failures increment `usage_failures` for the running gateway. Reports skip malformed or incomplete rows and return their count in `invalid_rows`. A process crash can lose queued records.

### Shared usage and quota history

Enable local history on each device. Open **Routes → Local usage history → Sync usage** or run `crabforge-cli usage-sync <folder>` with WebDAV `--user <name> --password-env DAV_PASSWORD` or S3 `--access-key-id <id> --secret-key-env AWS_SECRET_ACCESS_KEY`. Use the same folder and encryption passphrase on every device. The first run previews changes. Repeat with `--apply <revision>` for one exchange. Add `--every 0` to save a manual destination or `--every 3|15|30|60` to schedule exchanges while the gateway runs. The desktop suggests 15 minutes. Storage credentials and the passphrase are saved only on request after a successful apply.

`sync-schedule usage status|now|manual|off` controls this destination independently of the setup backup. `off` forgets the saved credentials and removes the downloaded snapshot for that destination. Remote objects and local accounting remain intact. A one-off exchange with another destination switches the displayed snapshot. A subsequent scheduled exchange returns to the saved destination.

Each installation creates a random ID in `usage-computer.json`. The device name in an upload is this ID. The storage service can see the ID, dates, sizes and access times. Files under `magpie/usage/` use Magpie's gzip-compressed `magpie-data` format with PBKDF2-SHA256 and AES-256-GCM. Daily objects are `<id>-YYYY-MM-DD.magpie-usage`. The latest quota series are in `<id>.magpie-quotas`. Keep `usage-publisher.key` with the installation. It authenticates the object name and contents inside the encrypted file. An installation can replace or expire only files it can verify as its own. Daily files expire on a successful sync by that installation after 90 local calendar days. An inactive device's files can remain on the server longer.

Only API activity eligible both at dispatch and at export can leave the device. Older records without an eligibility marker remain local. Personal subscriptions, plugin accounts, browser services, relays, offline providers, credentials, session IDs, prompts, replies and raw errors are excluded. Eligible rows carry upstream provider and model IDs, client labels, times, status, retry information, token and web operation counts, credits and estimated costs. Downloaded rows retain the reporting device's cost. Shared input counts include cache reads and writes exactly once. Reported copies with the same request ID are suppressed if already served. Otherwise the copy with the largest cost wins, followed by total tokens and then the smallest device ID.

`usage 7d --shared --by device` combines the local ledger with the last verified snapshot. `this` means the local device. Shared grouping also supports `model`, `client` and `day`. The report covers up to 30 days. Downloaded data stays separate from local CSV, key budgets, self-service totals, routing and uploads. A failed download or write verification leaves the previous snapshot visible. An interrupted run can leave verified files on the server. The next run compares their contents before uploading again.

Each sync authenticates the downloaded snapshot index with `usage-publisher.key`. If an older index has no signature or verification fails, run usage sync again to rebuild it from remote files. Scheduled sync reuses files only when their digests, the saved destination revision and remote versions match. A change to the remote listing during download stops publication of the new snapshot.

`quota-history` shows recent percentage readings already returned by supported API providers. `--shared` adds the downloaded series. Account labels use opaque identifiers. The history retains up to 45 days and 6,000 points per window. Flat stretches keep their endpoints. A new allowance cycle starts a separate line on the chart. Crabforge uses the provider's duration when available and recognizes common window labels such as `5-hour` or `Weekly`. Monthly periods count back one calendar month from the reset date. Viewing history makes no provider requests.

## OpenTelemetry

`otel_enabled` and `otel_metrics` default to `false`. Set `otel_endpoint` to an HTTP or HTTPS collector base URL without credentials, query or fragment. The exporter appends `/v1/traces` and, when metrics are enabled, `/v1/metrics`. OTLP/HTTP JSON export and local usage recording have independent settings.

`CRABFORGE_OTEL_ENABLED`, `CRABFORGE_OTEL_ENDPOINT` and `CRABFORGE_OTEL_METRICS` override saved settings at startup. `CRABFORGE_OTEL_HEADERS` requires an explicit environment endpoint. Headers and `OTEL_RESOURCE_ATTRIBUTES` accept comma-separated `name=value` pairs with percent encoding. `OTEL_SERVICE_NAME` sets `service.name`.

The exporter accepts a valid W3C `traceparent`. Request and attempt spans include timing, operation, client type, requested and upstream model IDs, provider, named gateway key label, outcome and available token and cost measurements. Attempt spans include admission waits and report nonzero queue time as `crabforge.queued_ms`. Prompts, replies, credentials, raw session IDs and plugin account names are excluded. Key labels, model names and operator-supplied resource attributes are visible to the collector.

The queue holds 128 records. A batch flushes at 32 records or after five seconds. Transport errors and HTTP 429, 502, 503 and 504 allow up to three delivery attempts. Rejected or dropped records contribute to the live failure counter. Shutdown allows three seconds to drain outstanding work. A slow or unavailable collector can lose records.

## Desktop measurements

The Windows x64 profile harness in [`gui/tool/route_motion_profile.dart`](../gui/tool/route_motion_profile.dart) mounts four pending routes, samples travel for 1,650 ms, then counts frames over a 600 ms wait. Each process repeats this five times. The comparison used Flutter 3.47.9 profile builds on a 60 Hz display, with four launches per version in alternating order and the same runner. Percentiles use the nearest rank over pooled frames. Memory is the median process resident set over twenty mounted samples per version.

| Metric | `c659b44` | Concurrent paths | Shared paths with cubic interpolation |
| --- | ---: | ---: | ---: |
| Frame samples | 1,337 | 1,143 | 1,189 |
| Build p95 / p99 (ms) | 0.733 / 3.496 | 0.752 / 9.443 | 0.662 / 6.810 |
| Raster p95 / p99 (ms) | 3.971 / 5.857 | 4.531 / 6.227 | 3.806 / 5.436 |
| Total span p95 / p99 (ms) | 26.455 / 52.934 | 26.765 / 59.987 | 23.375 / 49.996 |
| Build or raster over 16.67 ms | 10 | 9 | 6 |
| Frames during wait intervals | 0 | 0 | 1 |
| Median mounted RSS (MiB) | 133.275 | 134.623 | 134.748 |

Independent requests start concurrently. Fallback attempts within one request start in dispatch order, 140 ms apart when observed together. The baseline staggered all paths, so frame counts differ. The final version reduced build, raster and total span p95 in this run. Build p99 and median mounted RSS remained higher than the baseline. These measurements cover a synthetic graph on one host. The Antigravity adapter's initial frame buffer changed separately from 4 MiB to 16 KiB with bounded growth for larger frames.

To capture a local run, set `CRABFORGE_ROUTE_PROFILE` to an absolute writable JSON path in the environment, build `flutter build windows --profile --no-pub --target tool/route_motion_profile.dart` from `gui`, then launch `build/windows/x64/runner/Profile/crabforge.exe`. The harness writes the report and a companion PNG before exiting.
