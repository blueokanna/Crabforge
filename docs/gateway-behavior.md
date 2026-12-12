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

The gateway estimates input by dividing the UTF-8 byte length of recognized instructions, message text and tool data by four. At 95% of a known member window, a larger eligible member takes priority across nested groups. If all known fits are near capacity, the largest fit takes priority. Members with unknown sizes retain their eligibility. Smaller members remain available for fallback. A manual pick or established strict binding constrains this choice. Tokenizers, images, tool overhead and generation budgets can change the actual fit.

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

Qwen Code reads `$QWEN_HOME/settings.json` (default `~/.qwen/settings.json`). Crabforge checks `qwen --version` and falls back to the presence of a `providers` object. Version 0.x reads `modelProviders.openai` and one `context.autoCompactThreshold` fraction for all models. Version 1.x reads `contextWindow` and `maxOutputTokens` from each `providers.crabforge.models` entry. Generated output limits respect the effective context window, including manual window changes. Each field retains its own manual overrides. Migration removes the previously generated fraction. `agent grok` and `agent qwen` use isolated client homes and set `CRABFORGE_GATEWAY_KEY` for the launched process. When launching native profiles directly, supply this variable in the client environment.

Reapplying a profile updates the selected files. Codex reads `context_window` and `auto_compact_token_limit` from the generated catalog or `/v1/codex/models`. OpenCode uses `limit.context` and `limit.output` with its own compaction policy. Pi, Oh My Pi and DeepSeek Harness use `contextWindow` and `maxTokens`. Crush uses `context_window` and `default_max_tokens`. Restart clients that cache catalogs at startup.

Crabforge records a SHA-256 digest of the generated OpenCode provider under the gateway data directory. If the provider was edited, refresh preserves existing model entries and adds missing ones. Claude Code, DeepSeek Harness, Grok Build and Qwen Code use receipts for generated settings so subsequent writes can preserve manual changes. Saved profile selections and receipts exclude gateway credentials.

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

While a request waits, the gateway rechecks eligible alternatives as slots open and cooldowns expire. A cooldown alone does not start a queue. If a later group member goes first, its stream uses the configured first-content deadline while an eligible fallback remains. The last eligible member in dispatch order uses the ordinary transport timeout.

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

`routing` accepts `follow`, `order`, `rotate`, `weight`, `smart`, `usage`, `pace`, `drain`, `pace-drain`, `fast`, `cheap`, `free`, `expiring`, `free-cheap` and `fit` (also `small`). See [ranking](#ranking). The override applies to the group the client requests. Manual picks, nested groups, configured fallback groups and explicit plugin policies keep their own settings. Each override has its own rotation state. `weight` uses current or saved member weights, defaulting to one. `follow` uses the issuing key’s current strategy when present, then the group’s strategy. Aliases and service tiers are local to each key.

`tier` controls the top-level `service_tier` on OpenAI Chat Completions and Responses requests. `follow` uses the client’s request. `standard` removes the field. `fast` requests `priority`. `ultrafast` falls back to `priority` for unconfirmed bare model IDs, Codex models and catalogs that omit support for that level. A destination with an explicit list of supported tiers receives only an advertised override. Each fallback starts from the original request. `GET /v1/crabforge/limit` reports `routing` and `serviceTier`. The upstream may serve a different tier or omit it.

### Request and conversation limits

```sh
crabforge-cli gateway-key concurrency <id> 3
crabforge-cli gateway-key sessions <id> 8
crabforge-cli gateway-key concurrency <id> off
```

Both commands accept 1–1,000 or `off`. Omit the value to inspect the key. The desktop exposes both controls under **Gateway keys**. Each running gateway keeps its own counters. Compatible catalog refreshes retain them. Restarting the gateway clears them.

`concurrency` applies to model requests, including image generation, audio and embeddings. Token counting, discovery and MCP calls are exempt. A request waits for capacity on both the caller and its issuer. Eligible requests proceed in arrival order. Raising or removing a cap releases eligible requests already waiting. Lowering a cap lets admitted requests finish. The gateway checks the latest cap before reserving budget and rechecks waiting credentials every two seconds.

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

`crabforge-cli memory sync <url>` and `crabforge-cli gateway-key groups sync <url>` run on demand. The desktop provides the same destinations in the memory and account-group dialogs. Both operations can target the same encrypted file. A folder URL selects `crabforge.crabforge-backup` in that folder. A URL ending in `.crabforge-backup` or `.magpie-backup` addresses that file directly.

| Storage | Destination | Credential and options |
| --- | --- | --- |
| WebDAV | `https://dav.example.org/backups/` | `--user team --password-env DAV_PASSWORD` for HTTP Basic authentication. Omit both for anonymous access. |
| S3 | `s3://team-vault/backups` | `--access-key-id ID --secret-key-env S3_SECRET`. Set `--region` for AWS or `--endpoint https://storage.example.org` for a compatible service. `--path-style` puts the bucket in the path. |
| Azure Blob | `azure://teamstore/vault/backups` | `--sas-env AZURE_CONTAINER_SAS` reads a container SAS URL or token. `--account-key-env AZURE_STORAGE_KEY` reads a Base64 storage account key. The container must exist. |
| GitHub | `github://owner/private-repo/backups` | `--token-env GITHUB_TOKEN`. The token needs repository metadata access and Contents read access for preview and write access for commits. `--branch NAME` selects an existing branch. The default is the repository's default branch. |

The credential flags ending in `-env` name environment variables. An interactive terminal can prompt for the S3 secret, Azure credential or GitHub token when the flag is omitted. The encryption passphrase is a separate hidden prompt or the first line of standard input. The desktop clears the storage password or token when the storage type, destination URL, endpoint or account changes. Credentials in the destination URL and HTTP redirects are rejected. HTTP is supported only on numeric loopback addresses.

For Azure Blob, grant read access for previews and create and write access for uploads. In the desktop app, paste a complete container SAS URL in the masked credential field to fill an empty destination. For a subfolder or a specific file, enter the destination first. A full SAS URL must match the selected endpoint and container. Use `--endpoint https://teamstore.blob.core.chinacloudapi.cn` for Azure China or `--endpoint http://127.0.0.1:10000/devstoreaccount1` for Azurite with the `devstoreaccount1` account. Changing the credential for the same object preserves the sync baseline.

1. Run the sync command and review the reported changes. Preview does not write the remote object.
2. Repeat the command with the same destination and `--apply <revision>`. Supply the revision from that section's preview. Updating either section changes the remote file and invalidates pending previews of the other section.
3. If the file changed, preview again. The client reads back each upload and compares its bytes with the encrypted payload before applying local changes.

WebDAV, S3 and Azure Blob use `If-None-Match: *` for creation and `If-Match` with a strong ETag for replacement. S3 uses AWS Signature Version 4. The default signing region is `us-east-1`, or `auto` for Cloudflare R2 endpoints. Numeric endpoints and dotted bucket names use path-style addressing by default. GitHub stores the encrypted bytes through the Contents API. The client checks repository privacy, repository ID and default branch before writing and supplies the previous Git blob ID for updates. Each write creates a commit. The encrypted object size limit is 64 MiB.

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

## Management API

`gateway-key admin <id> local` grants management from a direct loopback connection with a loopback Host header. `any` also accepts permitted network connections when sharing is enabled. `off` revokes the role. Set roles in the desktop app or CLI. The API rejects browser requests carrying `Origin` or `Sec-Fetch-*`, peer tunnels and changes to administrator keys. Responses use `Cache-Control: no-store`. Use `Authorization: Bearer …` and send JSON objects for POST requests. Both `/v1/crabforge/admin/` and `/v1/magpie/admin/` accept these paths.

| Method and path | Operation |
| --- | --- |
| `GET providers`, `GET accounts`, `GET login/usage` | Inspect provider metadata, selectable accounts and quotas. Provider credentials are omitted. |
| `POST provider/{action}` | `save`, `delete`, `name`, `on`, `off`, `arrange`, `models`, `list`, `efforts`, `route` and `refresh`. `save` can create an HTTP provider or edit its endpoints and settings. `refresh` accepts `id` and reads an HTTP model directory using the configured credential. |
| `POST provider/concurrency`, `provider/at-once`, `provider/sessions`, `provider/rpm` | Send `{"id":"work","limit":2}`. Zero clears the bound. For `concurrency` and `at-once`, `null` restores the plugin default. `provider/save` also accepts the [provider limit fields](#provider-limits) for HTTP providers. |
| `POST provider/account-concurrency` | Send `{"id":"work","account":"primary","limit":1}`. Use `null` to restore inheritance or `0` to clear the cap for this account. |
| `POST provider/queue` | Send `{"id":"work","limit":4,"wait":15}`. `wait` is optional and measured in seconds. |
| `POST keys/{action}`, `POST login/{action}` | `keys/set` and `keys/remove` change a provider credential. `login/on`, `login/off` and `login/configure` edit a plugin account. `provider/accountcap`, `provider/windowcap`, `provider/usefirst`, `provider/route` and `provider/affinity` also accept an `account` ID. |
| `POST signin`, `GET signin/{id}`, `POST signin/{id}/cancel` | Start Codex device authorization with `{"agent":"codex"}`. Pending responses include the vendor URL and code. The initiating administrator can poll or send `{}` to cancel. |
| `GET gateway-keys`, `GET gateway-keys/models`, `GET gateway-keys/mcp`, `GET gateway-keys/account-windows` | Inspect key metadata and available grants. |
| `POST gateway-keys/{action}` | `add-key` accepts `name`, optional `readOnly` and optional `models`, `accounts` and `mcp` arrays. `rename-key`, `rotate-key`, `models-key`, `accounts-key`, `mcp-key`, `kinds-key`, `quotas-key`, `limit-key`, `on-key`, `off-key` and `remove-key` identify the target with `id` or `key`. Creation and rotation return a generated credential once. |
| `POST gateway-keys/access-key`, `redact-key`, `concurrency-key`, `sessions-key` | Supply the target ID and the corresponding field `readOnly`, `redact`, `maxConcurrency` or `maxSessions`. Use zero to clear a numeric cap. |
| `POST gateway-keys/aliases-key` | Send `{"key":"<id>","aliases":{"Daily":"group/review"}}`. An empty object clears the map. |
| `POST gateway-keys/routing-key`, `POST gateway-keys/tier-key` | Send `{"key":"<id>","routing":"free-cheap"}` or `{"key":"<id>","serviceTier":"fast"}`. Use `follow` to reset either setting. |
| `POST gateway-keys/move-key`, `reset-limit-key` | Supply the target ID and a zero-based `index`. Omit the index on reset to clear all budget counters. |
| `GET account-groups`, `POST account-groups/{action}` | List groups or use `add`, `set` and `remove` with `name`. Creation and edits require an `accounts` array of pins. |
| `GET routing-groups`, `GET routing-groups/{id}` | Inspect the routing order or one group definition. |
| `GET routing-templates`, `POST routing-groups/template` | Preview all six templates or create a group with `{"kind":"fast","name":"Quick replies"}`. Only `kind` is required. The server resolves members from its current catalog. |
| `POST routing-groups/{action}` | `create`, `update`, `save`, `copy`, `delete`, `switch`, `arrange`, `pick`, `defaults`, `show`, `share`, `import` and `refind`. Group fields use the routing share format. Partial updates retain omitted fields. Use `from` and the new `id` to rename. |

Changing a credential destination requires submitting a replacement key. Executable paths, credential environment variables and browser profiles are configured locally. Directory refresh and device authorization recheck the issuing administrator before saving the catalog. The gateway rechecks key permissions before returning delayed quota, account directory and self-service responses. Administrator and issuer keys must be edited locally.

## MCP router

Set `mcp_router` with `crabforge-cli mcp-router on` or the desktop network editor. The default is off. The running gateway checks the saved switch on requests and again before dispatch. Restart the gateway to bind a changed listen address. `GET /v1/crabforge/mcp` lists permitted library server names. The hub at `/mcp/crabforge/hub` exposes tools as `server__tool`. Append `/{agent}` to select servers assigned to that agent. `/mcp/{server}` and `/mcp/run/{server}` accept original tool names. `magpie` is accepted in place of `crabforge` for the directory and hub.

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

`gateway-key add Reader --model none --mcp files/read_file` issues a tool-only key. `gateway-key mcp <id> files search/query` replaces its scope with every tool on `files` and just `query` on `search`. `all` clears the restriction. `none` rejects all MCP endpoints with `gateway_key_no_mcp`. Keys without an MCP restriction can use every library server when the router is enabled. Model budgets do not meter external tool operations.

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

`--patience` controls additional rounds for transient API failures. A group's `0` inherits its enclosing setting, `-1` disables retries and a positive value specifies seconds up to 240. The global default is `-1`. Setting the global value to `0` selects sixty seconds. Backoff starts at two seconds and doubles to thirty seconds, with at most twelve retry rounds. The gateway excludes recognized credit, billing and queued-request errors from those rounds.

An ordinary API HTTP 429 with a positive `Retry-After` delay or future HTTP date pauses that provider and model. Overlapping windows retain the later deadline. When every eligible member is cooling down, the gateway returns HTTP 429 and the earliest remaining wait. Compatible catalog refreshes preserve cooldowns for retained models. Subscription adapters have [separate submission and retry semantics](subscription-plugins.md#executable-protocol-v1).

## Request masking

`gateway-key redact <id> follow` applies the gateway setting. `on` forces masking and `off` disables it for the selected key. An issuer’s `on` applies to every child. Its `off` applies only to the issuer. Omit the mode to inspect the saved key policy. `GET /v1/crabforge/limit` includes the inherited `redact` mode and effective `masking` flag. Key changes apply to new requests without a gateway restart.

`redact_requests` replaces recognized sensitive strings in JSON values with `[REDACTED]`. Detection covers common key formats, bearer tokens, private key blocks, email addresses and selected fields such as `password`, `api_key` and `client_secret`. The top-level routing model is preserved. The setting rejects multipart uploads. It does not scan arbitrary binary data, header values or files opened independently by a client or adapter.

`restore_redactions` requires `redact_requests`. Supported generation requests receive deterministic HMAC tags scoped to the gateway key, client and available session ID. Only values present in the current request enter its in-memory replacement table. The table holds up to 4,096 distinct values. The masked request must fit the 8 MiB body limit.

Successful uncompressed replies support restoration in recognized generated text and tool inputs, including JSON, SSE and newline-delimited JSON. An echoed tag can therefore reach a client tool as its original value. Headers, error replies, metadata and signatures remain untouched. Fragmented tags are tracked separately for parallel outputs. A pending batch flushes at 128 frames or 256 KiB. Oversized JSON or streaming frames pass through without further restoration. Restored secret bytes are limited to 8 MiB per reply.

## Usage and prices

**Routes** holds active attempts and up to 128 completed attempts in memory. Each attempt has its own `id`. Fallback attempts share the first attempt's `request_id`. Search for `#` followed by that number, or select an attempt to inspect its request. The graph shows up to four distinct client and provider paths on wide layouts and one on narrow layouts. The list retains repeated attempts. HTTP status can appear while a body is still arriving. Final `elapsed_ms` includes response completion. Session route attempts include `first_token_ms` and `tokens_per_second` when measurable. An HTTP 200 stream can still end with a body error.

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

### Local usage history

`usage_history` defaults to `false`. Stop the gateway to change **Gateway → Local usage history** or run `crabforge-cli usage on` or `usage off` before the next start. **Routes → Local usage history** can read saved data even when recording is disabled.

```sh
crabforge-cli usage today --by model
crabforge-cli usage 7d --by session
crabforge-cli usage 30d --by day
crabforge-cli usage all --csv > usage.csv
```

`today` is the default. `7d` and `30d` include today. `all` covers the retained 30-day interval. JSON reports accept `--by model|account|key|gateway-key|client|session|route|day`. `key` identifies the provider credential fingerprint and `gateway-key` identifies the client credential ID or `owner`. `model` identifies the answering or attempted upstream and `route` identifies the requested ID. Up to 4,096 distinct groups are reported individually. Additional groups contribute to `other` and the overall total.

Each CSV row represents one gateway dispatch attempt. `handed_on` indicates that a later attempt took over. Only the final attempt contributes to the request count and outcome. `retried` counts requests recovered by a later attempt. A protocol error after HTTP 200 contributes to failures. An interrupted client connection can leave partial usage. Measured, priced and swapped counts include every attempt with the corresponding data. Requests rejected before dispatch have no usage record.

JSONL and CSV distinguish `tier_asked` (client), `tier_sent` (submission) and `tier_served` (provider report). Claude's `speed` value of `fast` takes precedence over `service_tier`. ChatGPT's `auto` and `default` replies leave the reported tier unknown. Only configured remote gateways can override the sent tier or mark these replies ambiguous through `X-Magpie-Tier-Sent` and `X-Magpie-Tier-Unsaid`. `upstream_stop` preserves recognized protocol codes such as `tool_calls`, `end_turn`, `completed` and `MAX_TOKENS`. Missing and unrecognized values stay empty. These fields do not change tariff calculations.

Historical reports, CSV and self-service estimates use a snapshot of current prices with the original admission time. Renamed providers follow their saved aliases. Removed providers retain their original estimates. Budget settlement is independent of historical repricing.

Daily files under `usage/YYYY-MM-DD.jsonl` use the local date of the attempt. Rows include the provider, model, plugin account ID, timing, status and available token counts. HMAC-SHA256 fingerprints of session IDs, unrecognized client products and provider credentials use separate domains and retain 128 bits. Changing the gateway key changes these fingerprints. Prompt text, response bodies, raw credentials and raw session IDs are excluded. The live Routes view can still display session IDs.

Recording prunes files older than 30 local calendar days on startup and after a date change. Turning recording off leaves existing files in place. The writer accepts 256 queued jobs, up to 16 KiB per row and 32 MiB per day. Queue saturation and write failures increment `usage_failures` for the running gateway. Reports skip malformed or incomplete rows and return their count in `invalid_rows`. A process crash can lose queued records.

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
