// ignore: unused_import
import 'package:intl/intl.dart' as intl;

import 'app_localizations.dart';

// ignore_for_file: type=lint

/// The translations for English (`en`).
class AppLocalizationsEn extends AppLocalizations {
  AppLocalizationsEn([String locale = 'en']) : super(locale);

  @override
  String get subscriptionUsage => 'Subscription usage';

  @override
  String get registerSubscriptionPlugin => 'Register subscription plugin';

  @override
  String get connectCopilot => 'Connect GitHub Copilot';

  @override
  String get copilotAdapterFile => 'Select the Crabforge Copilot adapter';

  @override
  String get copilotRuntimeFile =>
      'Select the official Copilot runtime executable';

  @override
  String get subscriptionPluginTrust =>
      'Register only a local executable you trust.';

  @override
  String get subscriptionPluginBrowser => 'Complete sign-in in your browser.';

  @override
  String get subscriptionQuotaUnknown => 'Remaining quota unavailable';

  @override
  String get subscriptionAccountUnavailable => 'Account status unavailable';

  @override
  String get providerAdvanced => 'Advanced settings';

  @override
  String get providerProtocol => 'API protocol';

  @override
  String get providerApiKey => 'API key (optional)';

  @override
  String get invalidProviderApiKey =>
      'Enter up to 4096 printable ASCII characters without spaces.';

  @override
  String get customProvider => 'Custom provider';

  @override
  String get providerApiKeyHelp =>
      'Stored in Crabforge’s local data folder. Leave blank to keep the current credential.';

  @override
  String get quickClientSetup => 'Quick client setup';

  @override
  String get quickClientSetupHelp =>
      'Choose a detected client to see a recommended provider and connect it to this gateway.';

  @override
  String get clientCliReady => 'CLI found';

  @override
  String get clientAppReady => 'Desktop app found';

  @override
  String get clientProfileFound => 'Local profile found';

  @override
  String get clientNotDetected => 'CLI not detected';

  @override
  String get clientInstallGuide => 'Installation guide';

  @override
  String configureProvider(String name) {
    return 'Configure $name';
  }

  @override
  String get copyLaunchCommand => 'Copy launch command';

  @override
  String get clientLaunchHelp =>
      'Start the gateway, then run the copied command in your project.';

  @override
  String get clientFixedPort =>
      'Set a fixed listen port in Gateway to configure clients or copy launch commands.';

  @override
  String get configureClient => 'Write client configuration';

  @override
  String get configureClientHelp =>
      'Add the gateway address and model catalog to the client’s configuration. You can use the default location or choose an existing file.';

  @override
  String get chooseClientConfig => 'Choose file';

  @override
  String get openCodeConfigured =>
      'In OpenCode, run /reload, then use /connect to enter the gateway key and /models to select a Crabforge model.';

  @override
  String get harnessConfigured =>
      'Set the gateway key in CRABFORGE_API_KEY for settings.yaml or CRABFORGE_GATEWAY_KEY for a Cordis patch, then reopen DeepSeek Harness.';

  @override
  String get shellClientConfigured =>
      'Run the copied command in your terminal to open this configuration with the gateway key.';

  @override
  String get clientCommandCopied => 'Launch command copied';

  @override
  String get clientConnectionSettings => 'Connection settings';

  @override
  String get harnessSetupHelp =>
      'In DeepSeek Harness, open Settings, Models, then Add a custom provider. Use the provider ID, base URL, protocol and model ID below, then paste the Crabforge client key.';

  @override
  String get workBuddySetupHelp =>
      'In WorkBuddy, open Settings, Models, then Add Model and choose Custom. Enable Custom Protocol in Advanced Settings, then paste the endpoint, exact model ID and Crabforge client key. Enable tool calling for agent tasks.';

  @override
  String get harnessGatewayHelp => 'Start the gateway to copy its client key.';

  @override
  String get accountUsage => 'Accounts and balances';

  @override
  String get agyUsageHelp =>
      'In the signed-in Antigravity CLI, use /usage for model quotas and reset times, or /credits for your AI credit balance.';

  @override
  String get agyOpenCli => 'Open Antigravity CLI';

  @override
  String get agyManualSignIn => 'Sign in with an authorization code';

  @override
  String get agyAuthorizationHelp =>
      'If the CLI cannot open a browser, open the Google URL it prints and enter the authorization code in the CLI. Google determines which accounts and regions can sign in.';

  @override
  String get agySignInRequired =>
      'Open Antigravity CLI and sign in, then refresh usage here.';

  @override
  String get agyLaunchFailed =>
      'Could not open Antigravity CLI. Check your terminal and Antigravity settings.';

  @override
  String get agySharedGateway =>
      'Antigravity CLI uses the desktop gateway. To use your Google account, turn off that gateway or contact your administrator. You can still launch a Crabforge model directly.';

  @override
  String get usageRefresh => 'Refresh usage';

  @override
  String get usageApiBlocked =>
      'The provider reported insufficient balance for API requests.';

  @override
  String get usageApiBalance => 'API balance';

  @override
  String get extensions => 'Extensions';

  @override
  String get privacyGuard => 'Rust privacy hook';

  @override
  String get privacyGuardHelp =>
      'Blocks recognized secrets and email addresses in prompts. Requires crabforge-cli on the client’s PATH.';

  @override
  String get requestRedaction => 'Redact outgoing requests';

  @override
  String get requestRedactionHelp =>
      'Mask common API keys, bearer tokens, private keys and email addresses in JSON before forwarding. Multipart uploads are disabled while redaction is on.';

  @override
  String get requestRedactionRunning =>
      'Stop the gateway to change redaction settings.';

  @override
  String get noSubscriptionUsage =>
      'No usage windows were reported for this key.';

  @override
  String quotaUsed(String amount) {
    return '$amount used';
  }

  @override
  String quotaBalance(String amount) {
    return 'Remaining balance: $amount';
  }

  @override
  String quotaReset(String time) {
    return 'Resets $time';
  }

  @override
  String get quotaSeparate => 'Separate allowance or overage billing';

  @override
  String quotaWindow(String kind) {
    String _temp0 = intl.Intl.selectLogic(kind, {
      'allowance': 'Allowance',
      'month': 'Month',
      'session': 'Session limit',
      'extra': 'Extra usage',
      'monthly': 'Monthly credits',
      'purchased': 'Purchased credits',
      'free': 'Free credits',
      'credits': 'credits',
      'videos': 'videos',
      'other': 'Allowance',
    });
    return '$_temp0';
  }

  @override
  String quotaDuration(String unit, String amount) {
    String _temp0 = intl.Intl.selectLogic(unit, {
      'days': '$amount d',
      'hours': '$amount h',
      'other': '$amount min',
    });
    return '$_temp0';
  }

  @override
  String get memorySync => 'Sync memories';

  @override
  String get backupBucket => 'S3 bucket and folder';

  @override
  String get backupAzureContainer => 'Azure account, container and folder';

  @override
  String get backupAzureEndpoint => 'Blob endpoint URL (optional)';

  @override
  String get backupAzureCredential =>
      'Container SAS URL, SAS token or account key';

  @override
  String get backupEndpoint => 'Endpoint URL (optional for AWS)';

  @override
  String get backupRegion => 'Signing region (optional)';

  @override
  String get backupPathStyle => 'Use the bucket name in the URL path';

  @override
  String get backupAccessKey => 'Access key ID';

  @override
  String get backupSecretKey => 'Secret access key';

  @override
  String get backupRepository => 'Private GitHub repository and folder';

  @override
  String get backupBranch => 'Branch (optional)';

  @override
  String get backupToken =>
      'Repository token with Contents read and write access';

  @override
  String get memorySyncUrl => 'WebDAV collection or backup URL';

  @override
  String get memorySyncUser => 'WebDAV username (optional)';

  @override
  String get memorySyncPassword => 'WebDAV password';

  @override
  String get memorySyncPassphrase => 'Backup passphrase';

  @override
  String get memorySyncPreview => 'Preview';

  @override
  String get memorySyncApply => 'Apply sync';

  @override
  String get memorySyncComplete => 'Sync complete';

  @override
  String get syncSaved => 'Saved destination';

  @override
  String get syncSave => 'Save this destination';

  @override
  String get syncReplace => 'Replace the saved destination';

  @override
  String get syncSaveHelp =>
      'Apply sync to save credentials on this device. Scheduled sync runs while the gateway is active.';

  @override
  String get syncInterval => 'Sync interval';

  @override
  String get syncManual => 'Manual only';

  @override
  String get syncNow => 'Sync now';

  @override
  String get syncForget => 'Forget destination';

  @override
  String get syncFailed => 'The last sync failed.';

  @override
  String get syncLast => 'Last successful sync';

  @override
  String get syncNext => 'Next attempt';

  @override
  String get syncRetryAfter => 'Retry available at';

  @override
  String get syncUnavailable =>
      'The saved credentials couldn’t be opened. You can still sync once or forget this destination and save it again.';

  @override
  String memorySyncChanges(
    String downloaded,
    String updated,
    String removed,
    String uploaded,
  ) {
    return 'Download $downloaded · Update $updated · Remove $removed · Upload $uploaded';
  }

  @override
  String get memoryTidy => 'Nightly memory tidy';

  @override
  String get memoryTidyHelp =>
      'When enabled, the gateway starts the tidy after 3:00 AM local time. It sends saved memories to the selected model route to find duplicates and stale notes. Handwritten and pinned memories are protected.';

  @override
  String get memoryTidyRun => 'Tidy now';

  @override
  String get memoryTidyUndo => 'Undo last tidy';

  @override
  String memoryTidyChanged(String count) {
    return 'Memories changed ($count)';
  }

  @override
  String memoryTidyRestored(String count) {
    return 'Changes undone ($count)';
  }

  @override
  String get interfaceFont => 'Interface font';

  @override
  String get importSlashCommands => 'Import slash commands';

  @override
  String get commandImportSource =>
      'Markdown or TOML file, local folder, or Git URL';

  @override
  String get commandChooseFile => 'Choose command file';

  @override
  String get projectHookAssignment => 'Edit project hook assignment';

  @override
  String get sharedSubagents => 'Shared subagents';

  @override
  String get importSubagents => 'Import subagents';

  @override
  String get subagentImportSource => 'Markdown file, local folder, or Git URL';

  @override
  String get subagentChooseFile => 'Choose Markdown file';

  @override
  String get subagentChooseFolder => 'Choose source folder';

  @override
  String get subagentScanSource => 'Scan source';

  @override
  String get subagentImportTruncated =>
      'Only part of this source was scanned. Choose a smaller folder to see more files.';

  @override
  String subagentImportStatus(String status) {
    String _temp0 = intl.Intl.selectLogic(status, {
      'update': 'Update available',
      'unchanged': 'Already imported',
      'edited': 'Local edits kept',
      'other': '',
    });
    return '$_temp0';
  }

  @override
  String get findNativeResources => 'Find existing files';

  @override
  String get noNativeResources => 'No existing files found';

  @override
  String get nativeResourceScanLimit => 'Showing the first 512 files found.';

  @override
  String get adoptResourceDetails =>
      'Crabforge will manage this file at its current location. Unassigning the client can remove the unchanged file.';

  @override
  String get agentSubagents => 'Subagents';

  @override
  String get agentCommands => 'Slash commands';

  @override
  String get addSubagent => 'Add subagent';

  @override
  String get addSlashCommand => 'Add slash command';

  @override
  String get resourceUserScope => 'User profiles';

  @override
  String get noAgentResources => 'No entries saved';

  @override
  String get resourcePlacements => 'Publication details';

  @override
  String get agentResourceName => 'Name';

  @override
  String get agentResourceDescription => 'Description';

  @override
  String get agentResourcePrompt => 'Prompt';

  @override
  String get resourceSkillNames => 'Skill names, one per line';

  @override
  String get resourceMcpNames => 'MCP server names, one per line';

  @override
  String get commandArgumentHelp =>
      'Use \$ARGUMENTS for all arguments and \$1, \$2, … for individual arguments in compatible clients.';

  @override
  String get agentHooks => 'Hooks';

  @override
  String get syncHooks => 'Sync hook definitions';

  @override
  String get syncHooksHelp =>
      'Sync commands, events, matchers and timeouts. Client and project assignments stay on this device. Review each downloaded command before assigning it.';

  @override
  String get addHook => 'Add hook';

  @override
  String get editHook => 'Edit hook';

  @override
  String get adoptHook => 'Adopt hook';

  @override
  String get noHooks => 'No hooks saved';

  @override
  String get installedHooks => 'Hooks in client settings';

  @override
  String get removeInstalledHook => 'Remove installed hook';

  @override
  String get hookBackups => 'Hook backups';

  @override
  String get restoreHookBackup => 'Restore hook backup';

  @override
  String get hookBackupRestored => 'Restored';

  @override
  String get hookBackupChanged => 'Client settings have changed';

  @override
  String get hookBackupUnavailable => 'Original profile or file unavailable';

  @override
  String get hookName => 'Hook name';

  @override
  String get hookDescription => 'Description (optional)';

  @override
  String get hookEvent => 'Event';

  @override
  String get hookMatcher => 'Matcher';

  @override
  String get hookAllTools => 'All tools';

  @override
  String get hookShellTool => 'Shell commands';

  @override
  String get hookEditTool => 'File edits';

  @override
  String get hookCommand => 'Command run by the client';

  @override
  String get hookTimeout => 'Timeout in seconds (optional)';

  @override
  String get hookTurnEnd => 'End of turn';

  @override
  String get hookAfterTool => 'After tool use';

  @override
  String get hookBeforeTool => 'Before tool use';

  @override
  String get hookPrompt => 'Prompt submitted';

  @override
  String get hookSessionStart => 'Session start';

  @override
  String get hookExisting => 'Matching hook already exists';

  @override
  String get hookConflict => 'Existing hooks kept';

  @override
  String get agentEnvironment => 'Environment variables';

  @override
  String get syncEnvironment => 'Sync variable names';

  @override
  String get syncEnvironmentHelp =>
      'Only names are shared. Values and client assignments stay on this device. Enter a value locally before assigning a downloaded name.';

  @override
  String get noEnvironmentVariables => 'No variables saved';

  @override
  String get addVariable => 'Add variable';

  @override
  String get editVariable => 'Edit variable';

  @override
  String get variableName => 'Variable name';

  @override
  String get variableValue => 'Value';

  @override
  String get showVariableValue => 'Show value';

  @override
  String get hideVariableValue => 'Hide value';

  @override
  String get nativeVariableExists => 'Already set';

  @override
  String get nativeVariableConflict => 'Existing value kept';

  @override
  String get memoryLibrary => 'Memory';

  @override
  String get agentRules => 'Rules';

  @override
  String get agentSkills => 'Skills';

  @override
  String get skillGroups => 'Skill groups';

  @override
  String get editSkillGroup => 'Edit skill group';

  @override
  String get skillGroupHelp =>
      'Selecting a skill moves it from its previous group. Client assignments stay the same.';

  @override
  String get ungroupSkills => 'Dissolve group';

  @override
  String get ungroupedSkills => 'Ungrouped';

  @override
  String get noMatchingSkills => 'No matching skills';

  @override
  String get skillGroupsSkipped =>
      'Group changes were skipped. Check that all members are available and review any new or incompatible groups.';

  @override
  String get importSkill => 'Import skill';

  @override
  String get applySkills => 'Apply skills';

  @override
  String get noSkills => 'No skills imported';

  @override
  String get editSkill => 'Edit skill assignments';

  @override
  String get skillSourceFolder => 'Local folder or Git URL';

  @override
  String get checkSkillUpdate => 'Check for updates';

  @override
  String get browseRepositorySkills => 'Browse source skills';

  @override
  String get noRepositorySkills => 'No additional skills found in this source.';

  @override
  String get dismissSkillCandidate => 'Set skill aside';

  @override
  String get skillUpToDate => 'The skill files are current.';

  @override
  String get skillUpdateAvailable =>
      'New skill files are available. Use Reimport files to apply them.';

  @override
  String get skillRemovedUpstream =>
      'The selected folder no longer contains SKILL.md.';

  @override
  String get installedSkills => 'Installed skills';

  @override
  String get adoptSkill => 'Manage in Crabforge';

  @override
  String get adoptSkillHint =>
      'Crabforge will save a copy of these files and manage this folder. Unassigning the skill can remove the unchanged folder.';

  @override
  String get mcpLibrary => 'MCP library';

  @override
  String get mcpOAuthClient => 'Public OAuth client ID (optional)';

  @override
  String get mcpAccountLabel => 'Account name';

  @override
  String get mcpAddAccount => 'Add account';

  @override
  String get mcpExpired => 'Sign in again to renew access';

  @override
  String get mcpOAuthHelp =>
      'Sign in through your browser. Only the gateway owner on this device can use this server while signed in. Leave the ID blank for automatic registration.';

  @override
  String get assignMcpServer => 'Assign to this project';

  @override
  String get unassignMcpServer => 'Unassign from this project';

  @override
  String get syncMcpLibrary => 'Sync assignments';

  @override
  String get syncMcpDefinitions => 'Sync server definitions';

  @override
  String get syncCommands => 'Sync slash commands';

  @override
  String get syncSubagents => 'Sync subagents';

  @override
  String get syncResourcesHelp =>
      'Sync definitions in your user library. Downloads start unassigned. Review the prompts before assigning them to a client or project. The preview shows prompt size and a short fingerprint.';

  @override
  String get syncResourcesSkipped =>
      'Skipped definitions that are in use, sensitive, incompatible or awaiting review';

  @override
  String get syncMcpDefinitionsHelp =>
      'Review server definitions in the encrypted backup. Downloads start disabled. Sign-ins and project assignments stay on this device. Use environment references for credentials.';

  @override
  String get syncMcpDefinitionsSkipped =>
      'Servers skipped to preserve local settings or credentials';

  @override
  String get refreshSkill => 'Reimport files';

  @override
  String get projectMcp => 'Project MCP';

  @override
  String get addMcpServer => 'Add MCP server';

  @override
  String get editMcpServer => 'Edit MCP server';

  @override
  String get noMcpServers => 'No MCP servers configured';

  @override
  String get mcpServerName => 'Server name';

  @override
  String get mcpShared => 'Use the MCP router when enabled';

  @override
  String get mcpOnDemand =>
      'Load tools on demand above 10 tools for clients without tool search';

  @override
  String get mcpSessionAgents =>
      'Allow local MCP clients to search and read conversations and tool output from these agents';

  @override
  String get mcpKeepAlive => 'Keep the server running when idle';

  @override
  String get mcpIdle => 'Idle timeout in seconds';

  @override
  String get mcpDisabledTools => 'Disabled tools, separated by commas';

  @override
  String get addRule => 'Add rule';

  @override
  String get editRule => 'Edit rule';

  @override
  String get syncRules => 'Apply rules';

  @override
  String get syncRuleDefinitions => 'Sync rules';

  @override
  String get syncSkills => 'Sync skills';

  @override
  String get syncPlugins => 'Sync plugin bundles';

  @override
  String get syncPluginsHelp =>
      'Merge complete plugin folders in the encrypted backup. Review downloaded files before assigning them to a project. Sources, installations and project assignments stay on this device.';

  @override
  String get syncSkillsHelp =>
      'Sync groups, SKILL.md and supporting files, including scripts. Source paths and client assignments stay on this device. Review downloaded files before assigning a skill.';

  @override
  String get syncRuleDefinitionsHelp =>
      'Sync Markdown and file patterns. Downloaded rules are unassigned. Review the text and file scope before choosing clients. Rules without patterns apply to every conversation.';

  @override
  String get noRules => 'No rules saved';

  @override
  String get ruleName => 'Rule name';

  @override
  String get ruleBody => 'Markdown instructions';

  @override
  String get rulePaths => 'Path patterns (optional, one per line)';

  @override
  String get ruleRequired => 'This field is required.';

  @override
  String ruleStatus(String value) {
    String _temp0 = intl.Intl.selectLogic(value, {
      'applied': 'Applied',
      'pending': 'Pending',
      'removed': 'Removed',
      'conflict': 'Existing file kept',
      'other': 'Could not apply',
    });
    return '$_temp0';
  }

  @override
  String get agentSessions => 'Local sessions';

  @override
  String get allAgents => 'All agents';

  @override
  String get noAgentSessions => 'No local sessions found';

  @override
  String unreadableSessions(int count) {
    return 'Unreadable session files ($count)';
  }

  @override
  String get copySessionId => 'Copy session ID';

  @override
  String get sessionWorkingFolder => 'Working folder';

  @override
  String get sessionProfileFolder => 'Profile folder';

  @override
  String get distillTitle => 'Extract memories';

  @override
  String get distillPreview =>
      'Review the user messages below before sending them to the selected model route. New memories will be saved for review.';

  @override
  String get distillSend => 'Send to model';

  @override
  String get distillEmpty => 'No new memory candidates were found.';

  @override
  String get memorySourceQuote => 'Quote from the session';

  @override
  String get agentInstructions => 'User instructions';

  @override
  String get instructionSets => 'Instruction sets';

  @override
  String get linkInstructions => 'Link a Markdown file';

  @override
  String get linkedInstructionsHelp =>
      'Use the current file contents at publication. Linked sets stay on this device. Edit the original file to change the text.';

  @override
  String get followInstructions =>
      'Update this client when linked files change';

  @override
  String get stopFollowingInstructions => 'Stop automatic file updates';

  @override
  String get instructionSetIdHelp =>
      'Use a unique ID of up to 128 characters. Start with A–Z, a–z or 0–9. You can also use dots, hyphens and underscores.';

  @override
  String get addInstructionSet => 'New instruction set';

  @override
  String get editInstructionSet => 'Edit instruction set';

  @override
  String get instructionSetHelp =>
      'Enabled sets are combined in order for the selected clients. Preview the result before replacing the managed instructions for this client.';

  @override
  String get instructionExtra => 'Client additions';

  @override
  String get publishInstructions => 'Publish instructions';

  @override
  String get noInstructions => 'No instructions selected for this client';

  @override
  String get syncInstructions => 'Sync instruction sets';

  @override
  String get syncInstructionsHelp =>
      'Sync names and Markdown. Downloaded sets start disabled. Assignments, client additions and publication stay on this device.';

  @override
  String get moveEarlier => 'Move up';

  @override
  String get moveLater => 'Move down';

  @override
  String get antigravitySharedInstructions =>
      'Antigravity and agy share this file. Publishing memory here makes global and agy notes available to both clients.';

  @override
  String get agentMemoryDigest => 'User memory';

  @override
  String get agentMemoryDigestHelp =>
      'Publishing writes global memory and this agent’s memory to its user instructions.';

  @override
  String get autoPublishAgentMemory => 'Publish memory daily';

  @override
  String get autoPublishAgentMemoryHelp =>
      'Refresh the digest of active memories in this file while the gateway runs.';

  @override
  String get agentMemoryDigestEmpty =>
      'There are no active global or agent memories to publish.';

  @override
  String get projectMemory => 'Project memory';

  @override
  String get publishMemory => 'Publish digest';

  @override
  String get projectMemoryHelp =>
      'Publishing writes the digest to this project’s instructions. Anyone with access to the file can read it.';

  @override
  String get projectMemoryEmpty =>
      'This project has no active memories to publish.';

  @override
  String get searchMemories => 'Search memories';

  @override
  String get unreadableMemories => 'Unreadable memory files';

  @override
  String get noMemoriesFound => 'No matching memories';

  @override
  String get addMemory => 'Add memory';

  @override
  String get editMemory => 'Edit memory';

  @override
  String get memoryScope => 'Scope';

  @override
  String get memoryTags => 'Tags, one per line';

  @override
  String get memoryWhy => 'Reason (optional)';

  @override
  String get memoryKindLabel => 'Kind';

  @override
  String get memoryStateLabel => 'Status';

  @override
  String get pinMemory => 'Pin memory';

  @override
  String memoryKind(String value) {
    String _temp0 = intl.Intl.selectLogic(value, {
      'profile': 'Profile',
      'preference': 'Preference',
      'rule': 'Rule',
      'reference': 'Reference',
      'fact': 'Fact',
      'procedure': 'Procedure',
      'episode': 'Episode',
      'other': 'Kind',
    });
    return '$_temp0';
  }

  @override
  String memoryState(String value) {
    String _temp0 = intl.Intl.selectLogic(value, {
      'active': 'Active',
      'candidate': 'Candidate',
      'archived': 'Archived',
      'superseded': 'Superseded',
      'other': 'All statuses',
    });
    return '$_temp0';
  }

  @override
  String get projectInstructions => 'Project instructions';

  @override
  String get projectFolder => 'Project folder';

  @override
  String get openProject => 'Open project';

  @override
  String get restoreInstructions => 'Restore previous version';

  @override
  String get relayFallback => 'Fallback relay circuit address (optional)';

  @override
  String get listView => 'List view';

  @override
  String get gridView => 'Grid view';

  @override
  String get gatewayProtocol => 'Gateway protocol';

  @override
  String get nativeModelProtocol => 'Use each model’s native protocol';

  @override
  String get roleModels => 'Role models';

  @override
  String get roleModelId => 'Model ID';

  @override
  String get resetRole => 'Reset role';

  @override
  String get syncModelCatalog => 'Sync model catalog';

  @override
  String get thinkingLevels => 'Thinking levels';

  @override
  String get sessionThinking => 'Session thinking level';

  @override
  String get mcpVision => 'MCP image recognition';

  @override
  String get mcpGeneration => 'MCP image and video generation';

  @override
  String get mcpImageModel => 'Image generation model';

  @override
  String get mcpVideo => 'Allow video generation';

  @override
  String get mcpVideoModel => 'Video generation model';

  @override
  String get mcpWebSearch => 'Web search and page reading';

  @override
  String get mcpWebSearchHelp =>
      'Codex can search with the MCP router off. Enable the router to expose both tools over MCP.';

  @override
  String get mcpSearchCount => 'Default search results';

  @override
  String get mcpMergeSearch => 'Merge results with…';

  @override
  String get mcpFallbackSearch => 'Add fallback…';

  @override
  String get searchFallbackHelp =>
      'Fallbacks run in order. If the primary hits a quota, credit or rate limit and all fallbacks fail, the gateway can try up to two other authorized providers.';

  @override
  String get searchApiPlan => 'Additional search APIs';

  @override
  String get searchApiFirst => 'Try search APIs first';

  @override
  String get managedSearch => 'Use gateway search in conversations';

  @override
  String get managedSearchHelp =>
      'Use this plan for live web searches in chats and Codex. Pinned accounts and cached or indexed searches keep their original route.';

  @override
  String get codexWebRunKeep => 'Keep profile setting';

  @override
  String get codexWebRunLive => 'Live search';

  @override
  String get codexWebRunCached => 'Cached only';

  @override
  String get codexWebRunHelp =>
      'New profiles start with search disabled. Live search uses the gateway. Cached search requires a compatible relay.';

  @override
  String get searchApiOrderHelp =>
      'If the first option fails, the gateway sends the query to the other. A completed search with no matches ends the query.';

  @override
  String get mcpOptionalKey => 'optional';

  @override
  String get mcpKeySelection => 'API key selection';

  @override
  String get mcpRotateKeys => 'Rotate keys';

  @override
  String get mcpOrderedKeys => 'Use keys in order';

  @override
  String get thinkingAuto => 'Automatic';

  @override
  String get thinkingMinimal => 'Minimal';

  @override
  String get thinkingLow => 'Low';

  @override
  String get thinkingMedium => 'Medium';

  @override
  String get thinkingHigh => 'High';

  @override
  String get thinkingExtraHigh => 'Extra high';

  @override
  String get thinkingMax => 'Maximum';

  @override
  String get ompProfile => 'Oh My Pi profile';

  @override
  String get advisorSettings => 'Advisor settings';

  @override
  String get advisorReview => 'When to review';

  @override
  String get advisorWait => 'Pending reviews before waiting';

  @override
  String get advisorWake => 'Minimum note severity to resume';

  @override
  String get inheritSetting => 'Use profile default';

  @override
  String get everyTurn => 'Every turn';

  @override
  String get runEnd => 'At the end of the run';

  @override
  String get allReviews => 'Wait for all reviews';

  @override
  String get minorNote => 'Minor issue';

  @override
  String get concernNote => 'Concern';

  @override
  String get blockerNote => 'Blocker';

  @override
  String get memberPatterns => 'Model patterns, one per line';

  @override
  String get automaticDistillation => 'Automatic memory extraction';

  @override
  String get automaticDistillationHelp =>
      'While the gateway is running, Crabforge sends user messages from quiet sessions to the selected model route. Review the resulting candidates in the memory library.';

  @override
  String get distillationEnabled => 'Enabled';

  @override
  String get distillationLookback => 'Lookback in days';

  @override
  String get allSessions => 'All listed sessions';

  @override
  String get distillationRun => 'Read now';

  @override
  String distillationStarted(String date, String time) {
    return 'Last run started $date at $time';
  }

  @override
  String distillationSummary(String attempted, String read, String proposed) {
    return 'Attempts $attempted · Sessions read $read · New candidates $proposed';
  }

  @override
  String get reviewMemoryCandidates => 'Review candidate memories';

  @override
  String get pluginBundles => 'Shared plugin library';

  @override
  String get piProjectPackages => 'Pi project packages';

  @override
  String get claudeProjectPackages => 'Claude Code project plugins';

  @override
  String get codexProjectPackages => 'Codex project plugins';

  @override
  String get antigravityProjectPackages => 'Antigravity project plugins';

  @override
  String get workspacePluginConfirm =>
      'The client can run code from the reviewed plugin when you open this trusted project.';

  @override
  String get claudePackageConfirm =>
      'Claude Code will install the reviewed plugin for this project. It can run plugin hooks when you open the project.';

  @override
  String get piPackageConfirm =>
      'Pi can run package extensions when you open a trusted project.';

  @override
  String get piExportAssignments => 'Export assignments';

  @override
  String get piApplyAssignments => 'Apply assignments';

  @override
  String get piAssignmentsTooLarge => 'The assignment file exceeds 1 MiB.';

  @override
  String piPackageStatus(String status) {
    String _temp0 = intl.Intl.selectLogic(status, {
      'available': 'Available to assign',
      'applied': 'Assigned',
      'pending': 'Ready to sync',
      'detached': 'Bundle removed from library',
      'conflict': 'Existing entry kept',
      'other': '',
    });
    return '$_temp0';
  }

  @override
  String get importPluginBundle => 'Import plugin bundle';

  @override
  String get previewPluginBundle => 'Preview bundle';

  @override
  String get pluginBundleSource => 'Plugin folder, manifest, or Git URL';

  @override
  String get noPluginBundles => 'No plugin bundles saved.';

  @override
  String get otherPluginEntries => 'Other manifest entries';

  @override
  String get noBundleResources => 'No resources in this file.';

  @override
  String get copyBundleResource => 'Copy to library';

  @override
  String get bundleResourceCopied => 'Copied to library';

  @override
  String get openPluginArchive => 'Open TAR archive';

  @override
  String get exportPluginArchive => 'Export plugin archive';

  @override
  String get pluginArchiveSaved => 'Plugin archive saved';

  @override
  String get pluginCatalog => 'Browse plugins';

  @override
  String get noAvailablePlugins =>
      'No plugins available from these marketplaces.';

  @override
  String get exportPluginSettings => 'Export plugin settings';

  @override
  String get importPluginSettings => 'Import plugin settings';

  @override
  String get claudePlugins => 'Claude Code plugins';

  @override
  String get pluginMarketplaces => 'Marketplaces';

  @override
  String get addPluginMarketplace => 'Add marketplace';

  @override
  String get pluginSource => 'Marketplace path or URL';

  @override
  String get installPlugin => 'Install plugin';

  @override
  String get nativePluginRegistry => 'Native plugin registry';

  @override
  String get nativePluginOpenIndex => 'Open registry file';

  @override
  String get nativePluginSearch => 'Search plugins';

  @override
  String get nativePluginNoResults => 'No matching plugins';

  @override
  String get nativePluginUnavailable => 'No executable for this platform';

  @override
  String get nativePluginDigest => 'SHA-256 from the publisher’s release';

  @override
  String get nativePluginRuntime => 'Select the local runtime';

  @override
  String get pluginLocalProfile =>
      'Allow the plugin to use my existing CLI sign-in';

  @override
  String get pluginVerifiedBundle =>
      'I verified the release package. Use the bundled SHA-256.';

  @override
  String get pluginStandardBilling =>
      'Standard Z.ai or BigModel API usage is billed separately. Do not use a Coding Plan key.';

  @override
  String get pluginFreeModels =>
      'OpenCode CLI · zero-price Zen chat models only';

  @override
  String get nativePluginTrust =>
      'This executable will run with your user permissions. Verify the publisher before installing.';

  @override
  String get updatePlugin => 'Update plugin';

  @override
  String get enablePlugin => 'Enable plugin';

  @override
  String get disablePlugin => 'Disable plugin';

  @override
  String get pluginEnabled => 'Enabled';

  @override
  String get noClaudePlugins =>
      'No Claude Code plugins installed for this scope.';

  @override
  String get shareGroup => 'Copy group to share';

  @override
  String get groupCopied => 'Group copied to clipboard';

  @override
  String get importGroup => 'Import group';

  @override
  String get sharedGroupText => 'Shared group text';

  @override
  String get replaceGroup => 'Replace an existing group with the same ID';

  @override
  String get missingMembers => 'Unavailable members';

  @override
  String get replacedMembers => 'Member substitutions';

  @override
  String routeSession(String id) {
    return 'Session $id';
  }

  @override
  String get enableGroup => 'Enable group';

  @override
  String get disableGroup => 'Disable group';

  @override
  String get listGroupModels => 'Show member models in client catalogs';

  @override
  String get copyGroup => 'Duplicate group';

  @override
  String get groupNote => 'Group note (optional)';

  @override
  String get firstContentSeconds => 'First content timeout (seconds)';

  @override
  String get groupFirstContentHelp =>
      'Use 0 to inherit or -1 to wait for the member.';

  @override
  String get defaultFirstContentHelp =>
      'Default for route groups. Use 0 or -1 to wait for each member.';

  @override
  String get invalidFirstContent =>
      'Enter a whole number from -1 to 2147483647.';

  @override
  String get groupPatienceSeconds => 'Retry patience (seconds)';

  @override
  String get groupPatienceHelp => 'Use 0 to inherit, or -1 to disable retries.';

  @override
  String get groupRoutingRules => 'Routing rules (JSON)';

  @override
  String get invalidGroupRoutingRules =>
      'Enter a JSON array of rules or a JSON object with a rules array.';

  @override
  String get classifyTimeoutSeconds => 'Classifier timeout (seconds)';

  @override
  String get classifyTimeoutHelp =>
      'Use 1 to 60 seconds, or 0 for the 15-second default.';

  @override
  String get defaultGroupPatienceHelp =>
      'Use 0 for 60 seconds, or -1 to disable retries.';

  @override
  String get invalidGroupPatience => 'Enter a whole number from -1 to 240.';

  @override
  String get enableMember => 'Enable member';

  @override
  String get disableMember => 'Disable member';

  @override
  String get manualRouting => 'Manual selection';

  @override
  String get selectMember => 'Select this member';

  @override
  String get providerCatalogs => 'models.dev catalog IDs (optional)';

  @override
  String get anthropicAuthHeader => 'Anthropic API key header';

  @override
  String get deepseekNativeFetch =>
      'Let DeepSeek Flash open pages during web searches';

  @override
  String get providerSearches =>
      'This provider runs web searches on Messages or Responses';

  @override
  String get automaticAuthHeader => 'Automatic';

  @override
  String get autoGroups => 'Group matching models across providers';

  @override
  String get restoreGroup => 'Restore group';

  @override
  String get vertexProject => 'Vertex AI project settings';

  @override
  String get cloudProjectId => 'Google Cloud project ID';

  @override
  String get vertexLocation => 'Vertex AI location';

  @override
  String get googleCredentials => 'ADC file (optional)';

  @override
  String get impersonateAccount => 'Service account to impersonate (optional)';

  @override
  String get models => 'Models';

  @override
  String get modelCopied => 'Model ID copied';

  @override
  String get noModelsFound => 'No matching models';

  @override
  String get routingStrategy => 'Routing strategy';

  @override
  String get listedOrder => 'Listed order';

  @override
  String get weightedOrder => 'Weighted round robin';

  @override
  String get quotaSoonest => 'Earliest quota reset';

  @override
  String get quotaLeastUsed => 'Least used first';

  @override
  String get quotaPace => 'Weekly quota left per hour';

  @override
  String get quotaPaceDrain => 'Use expiring quota one account at a time';

  @override
  String get routeReceiving => 'Receiving response';

  @override
  String get routeFirstToken => 'First token';

  @override
  String get routeQueued => 'Queue time';

  @override
  String get routeTierAsked => 'Requested tier';

  @override
  String get routeTierSent => 'Sent tier';

  @override
  String get sentModel => 'Model sent upstream';

  @override
  String get listedModelId => 'Catalog model ID';

  @override
  String get modelApi => 'Upstream API';

  @override
  String get modelSpeed => 'Service tier';

  @override
  String get inheritTier => 'Inherit service tier';

  @override
  String get offerFast => 'Offer Fast to clients';

  @override
  String get offerFastHelp =>
      'Enable Fast for a relay that supports it but omits it from the catalog. The default tier stays the same.';

  @override
  String get clientSpeeds => 'Client overrides';

  @override
  String get memberSpeeds => 'Member overrides';

  @override
  String get tierUnavailable => 'Unavailable with this API';

  @override
  String get listedModelIdHelp =>
      'Clients and route groups use this ID. Clear it to restore the provider’s original ID.';

  @override
  String get sentModelHelp =>
      'Use * for the catalog model ID. Clear this field to inherit the default. Applies to Chat, Responses and Messages, including token counts.';

  @override
  String get usageCredits => 'Credits used';

  @override
  String get usageWebSearches => 'Web searches';

  @override
  String get usagePageReads => 'Pages read';

  @override
  String get creditRate => 'Credits per request';

  @override
  String get routeTierServed => 'Reported tier';

  @override
  String get routeUpstreamStop => 'Upstream stop reason';

  @override
  String get routeCheap => 'Lowest configured price';

  @override
  String get keyRoutingFollow => 'Use group strategy';

  @override
  String get quotaDrain => 'Use each account until exhausted';

  @override
  String get routeFree => 'Free models first, then listed order';

  @override
  String get routeExpiring => 'Free quota expiring soonest, then quota reset';

  @override
  String get routeFreeCheap => 'Free quota expiring soonest, then lowest price';

  @override
  String get routeSmall => 'Smallest fitting context';

  @override
  String get routeFast => 'Fastest recent streams';

  @override
  String get accountFirst => 'Move to the top of the account list';

  @override
  String get accountCap => 'Maximum quota used';

  @override
  String get accountExcluded => 'Excluded model IDs, one per line';

  @override
  String get accountPool => 'Settings for all accounts in this plugin';

  @override
  String get accountAffinity => 'Session affinity';

  @override
  String get accountPrefer => 'Prefer the last account';

  @override
  String get accountSession => 'Balance new sessions';

  @override
  String get accountStrict => 'Keep the same account or return an error';

  @override
  String get reportedTokens => 'Reported tokens';

  @override
  String get modelProfiles => 'Client model profiles';

  @override
  String get syncProfiles => 'Sync model profiles';

  @override
  String get syncProviders => 'Sync providers';

  @override
  String get syncProvidersHelp =>
      'Sync HTTPS API endpoints and model catalogs. New providers start disabled. Keys and sign-ins stay on this device. A different endpoint or a deletion on another device leaves your provider intact.';

  @override
  String get syncProvidersSkipped =>
      'Providers skipped because they are local, incompatible or missing on one device';

  @override
  String get syncSettings => 'Sync gateway settings';

  @override
  String get syncAgents => 'Sync current models';

  @override
  String get syncAgentsHelp =>
      'Sync the selected model and supported thinking level for connected clients. Review changes before applying. Accounts and saved model lists stay separate.';

  @override
  String get syncAgentsSkipped =>
      'Clients with unavailable or private selections were skipped';

  @override
  String get syncAgentFiles => 'Sync client preferences';

  @override
  String get syncAgentFilesHelp =>
      'Merge supported preferences in existing Claude Code, Codex and Pi settings. Review permissions and sandbox changes before applying. Scheduled sync skips these changes. Accounts and models stay local.';

  @override
  String get syncAgentFilesSkipped => 'Skipped files and preferences';

  @override
  String get geminiGatewayHelp =>
      'Save this model for agent gemini --saved. Gateway launches use a separate Gemini CLI profile and keep your Google sign-in settings intact.';

  @override
  String get agyGatewayHelp =>
      'Save this model for agent agy --saved. Run agent agy without options to use your Google account. Your Antigravity CLI settings stay on this device.';

  @override
  String get agySubagent => 'Subagent model';

  @override
  String get agyFastTools => 'Batch workspace tools';

  @override
  String get agyFastToolsHelp =>
      'For trusted projects. Antigravity CLI and desktop can search, read and edit files, run shell commands and add a project summary to new sessions. Restart Antigravity after changing this setting.';

  @override
  String get agyRequestedModel => 'Use the model requested by agy';

  @override
  String get agySubagentHelp =>
      'Routes built-in Gemini requests from subagents, swarm workers and the main session. If the route is unavailable or the key lacks access, the gateway keeps the requested model.';

  @override
  String get syncSettingsHelp =>
      'Sync routing timeouts, media models and search preferences. Credentials, network access and privacy settings stay on this device.';

  @override
  String get searchFallbacks => 'Fallback search providers and models';

  @override
  String get modelProfileName => 'Profile name';

  @override
  String get modelProfileHelp =>
      'Choose a list for each client. The first model is the default where supported. Applying a profile updates the selected clients’ configuration files.';

  @override
  String get applyModelProfile => 'Apply profile';

  @override
  String get tokenInput => 'Input';

  @override
  String get tokenOutput => 'Output';

  @override
  String get tokenCache => 'Cache read / write';

  @override
  String get tokenRates => 'USD per million tokens';

  @override
  String get modelLimits => 'Model settings';

  @override
  String get contextWindow => 'Context window';

  @override
  String get outputLimit => 'Maximum output tokens';

  @override
  String get limitHelp =>
      'Use a token count such as 128k or 1m. Clear a field to inherit its default.';

  @override
  String get invalidLimit => 'Enter 1–4,294,967,295 tokens.';

  @override
  String get usageAlias => 'Usage alias';

  @override
  String get usageAliasHelp =>
      'Group usage under this model ID across providers. Each request keeps its own price. Clear to remove the alias.';

  @override
  String get largestWindow => 'Largest member window';

  @override
  String get smallestWindow => 'Smallest member window';

  @override
  String get fixedWindow => 'Custom window';

  @override
  String get compactAt => 'Compact at (tokens)';

  @override
  String get longConversations => 'Long conversations';

  @override
  String get compactHelp =>
      'Model, provider and group thresholds take priority. Grok Build uses its own default under the shared automatic policy. Reapply saved profiles to update client files.';

  @override
  String get compactPolicy => 'Compaction policy';

  @override
  String get sharedPolicy => 'Shared policy';

  @override
  String get compactPercent => 'Window used before compaction (%)';

  @override
  String get percentRange => 'Enter a whole number from 1 to 100.';

  @override
  String get defaultWindow => 'Catalog default window';

  @override
  String get fullWindow => 'Full available window';

  @override
  String get clientWindows => 'Client context windows';

  @override
  String get clientWindowsHelp =>
      'Set the window each client sees. Clear a field to inherit its default. Reapply saved profiles to update their files.';

  @override
  String get catalogRates => 'Catalog rates';

  @override
  String get otelExport => 'OTLP export';

  @override
  String get gatewayKeys => 'Gateway keys';

  @override
  String get keyAdd => 'Add key';

  @override
  String get keyGroups => 'Account groups';

  @override
  String get keyGroupExport => 'Export encrypted backup';

  @override
  String get keyGroupImport => 'Import encrypted backup';

  @override
  String get keyGroupSync => 'Sync account groups';

  @override
  String get keyGroupLocal => 'Changes on this device';

  @override
  String get keyGroupRemote => 'Changes in remote storage';

  @override
  String get keyGroupUnchanged => 'No changes';

  @override
  String routeServedModel(String model) {
    return 'Reported model $model';
  }

  @override
  String get keyAddGroup => 'Add account group';

  @override
  String get keyShareQuotas => 'Allow local quota queries';

  @override
  String get keyShareMemory =>
      'Allow reading and writing shared memory via MCP';

  @override
  String get keyChatOnly => 'List chat models only';

  @override
  String get shareLan => 'Share on the local network';

  @override
  String get keyAdmin => 'Gateway administration';

  @override
  String get keyAdminLocal => 'This computer only';

  @override
  String get keyAdminAny => 'This computer and shared network';

  @override
  String get keyAdminHelp =>
      'Administrators can create keys, change budgets and edit routing and account groups.';

  @override
  String get keyReadOnly => 'Read-only access';

  @override
  String get keyReadOnlyHelp =>
      'Allow usage, limits and permitted quota and activity queries only. Enabling this removes administrator and issuer roles.';

  @override
  String get keyFollow => 'Use gateway settings';

  @override
  String get keyServiceTier => 'OpenAI service tier';

  @override
  String get keyTierFollow => 'Use the requested tier';

  @override
  String get keyTierStandard => 'Standard';

  @override
  String get keyAliases => 'Model aliases';

  @override
  String get keyAliasesHelp =>
      'Give a model or group a name for this key. Permissions and budgets still apply to the original target.';

  @override
  String get keyAliasAdd => 'Choose a model or group to name';

  @override
  String get keyAliasName => 'Name shown to the client';

  @override
  String get keyAliasInvalid =>
      'Choose an allowed target and a unique name of up to 120 bytes without spaces or patterns.';

  @override
  String get keyConcurrency => 'Concurrent requests';

  @override
  String get providerLimits => 'Request limits';

  @override
  String get providerLimitsHelp =>
      'Each account or API key shares its limits across all models. Leave fields blank to use plugin defaults where available. Enter 0 to remove a limit.';

  @override
  String get providerRpm => 'Requests per minute';

  @override
  String get providerActiveAccounts => 'Accounts in use at once';

  @override
  String get providerQueueSize => 'Queued requests';

  @override
  String get providerQueueWait => 'Queue timeout (seconds)';

  @override
  String get providerOverridesHelp =>
      'Set concurrency for individual accounts or keys. Leave blank to inherit the provider limit or enter 0 for unlimited requests.';

  @override
  String get keyConcurrencyHelp =>
      'Enter 1–1,000 or leave blank for no limit. Extra requests wait in order until a response finishes.';

  @override
  String get keySessions => 'Active conversations';

  @override
  String get keySessionsHelp =>
      'Enter 1–1,000 or leave blank for no limit. At the limit, existing conversations can continue. Inactive conversations expire after 30 minutes.';

  @override
  String get keyTemporary => 'Temporary key';

  @override
  String get keyMinutes => 'Lifetime in minutes (1–43,200)';

  @override
  String get keyExpiry => 'Expires';

  @override
  String get keyParent => 'Issuing key';

  @override
  String get keyIssuer => 'Allow issuing temporary keys';

  @override
  String get keyIssuerHelp =>
      'Temporary keys inherit the issuing key’s permissions and share its budgets. Additional limits apply to each key separately.';

  @override
  String get shareLanHelp =>
      'Listen on all interfaces over HTTP. Remote clients need a named gateway key.';

  @override
  String get allowedIps =>
      'Allowed IPs or CIDR ranges, one per line (empty allows all)';

  @override
  String get keyExclude => 'Exclude the next selection';

  @override
  String get keyNoModels => 'Deny all models';

  @override
  String get keyNoMcp => 'Deny all MCP servers';

  @override
  String get mcpRouterHelp =>
      'Authenticated clients can run library tools, including local commands. Limit access per key. Saving updates supported project files automatically. Routed projects require a fixed port.';

  @override
  String get keyLimits => 'Usage limits';

  @override
  String get keyResetLimit => 'Reset usage';

  @override
  String get keyAddLimit => 'Add a limit';

  @override
  String keyReserved(String amount) {
    return 'Reserved $amount';
  }

  @override
  String get keyAccountWindow => 'Account quota window';

  @override
  String get keyCustom => 'Existing client key (optional)';

  @override
  String get keyCustomHelp =>
      'Leave blank to generate a key. Use 8–256 printable ASCII characters without spaces or the sk-forge- prefix.';

  @override
  String get keyCountCache => 'Count cache reads';

  @override
  String get keyPeriodHelp =>
      'Choose a window or enter an interval in hours (5h) or days (10d). Set a token cap, a cost cap or both. All active limits apply.';

  @override
  String get keyRename => 'Rename';

  @override
  String get rotateKey => 'Rotate key';

  @override
  String get rotateKeyHelp =>
      'The current credential will stop working for new requests.';

  @override
  String get keyAccounts => 'Allowed accounts';

  @override
  String get keyAll => 'Unrestricted';

  @override
  String get keyOnce => 'Copy this key now. It can only be displayed once.';

  @override
  String get keyScopeHelp =>
      'An empty list allows all. A group grants access through that group. Account restrictions also apply to fallback requests.';

  @override
  String get otelHelp =>
      'Send request timing, model and provider IDs, client type, status, token counts and estimated costs to a collector. Prompts, replies, session IDs and account names stay local.';

  @override
  String get otelEndpoint => 'Collector base URL';

  @override
  String get otelInvalid =>
      'Enter an HTTP or HTTPS URL without credentials, query or fragment.';

  @override
  String get otelMetrics => 'Export latency and token histograms';

  @override
  String get otelFailures => 'Incomplete OTLP exports';

  @override
  String get cacheReadPrice => 'Cache read';

  @override
  String get cacheWritePrice => 'Cache write';

  @override
  String get cacheWriteHour => 'Cache write (1 hour)';

  @override
  String get contextRate => 'Long-context price';

  @override
  String get contextAbove => 'Input tokens above';

  @override
  String get invalidPriceThreshold =>
      'Enter a positive whole number not used by another tier.';

  @override
  String get priceStart => 'Start';

  @override
  String get priceEnd => 'End';

  @override
  String get priceMultiplier => 'Price multiplier';

  @override
  String get priceWindow => 'Rate window (UTC)';

  @override
  String get priceWindowHelp =>
      'The first matching window multiplies the provider rate. Leave days or models empty to include all. Overnight windows start on the selected day.';

  @override
  String get tokenReasoning => 'Reasoning';

  @override
  String get estimatedCost => 'Estimated cost';

  @override
  String get usageBreakdown => 'Usage breakdown';

  @override
  String get bySession => 'By session';

  @override
  String get byAccount => 'By provider and account';

  @override
  String get byModel => 'By model';

  @override
  String get contextUsed => 'Context used';

  @override
  String get affinityDefault => 'Use provider settings';

  @override
  String get affinityTurn => 'Keep the route for one turn';

  @override
  String get affinityStrict => 'Keep the route or return an error';

  @override
  String get usageHistory => 'Local usage history';

  @override
  String get syncUsage => 'Sync usage';

  @override
  String get syncUsageHelp =>
      'Enable local usage history first. WebDAV or S3 stores encrypted daily files for 90 days. Share API providers, models, client names, times, status, token counts, costs and quota readings. Personal subscriptions, prompts, keys and sessions stay on this device.';

  @override
  String get sharedUsage => 'Usage across devices';

  @override
  String get byDevice => 'By device';

  @override
  String get thisDevice => 'This device';

  @override
  String get quotaHistory => 'Quota history';

  @override
  String get noQuotaHistory => 'No quota readings in the last 45 days.';

  @override
  String get usageHistoryHelp =>
      'Store request metadata and token counts for 30 days. Session IDs are hashed.';

  @override
  String usageDays(int days) {
    return 'Last $days days';
  }

  @override
  String usageCounts(int requests, int retried, int failed, int cancelled) {
    String _temp0 = intl.Intl.pluralLogic(
      requests,
      locale: localeName,
      other: '$requests requests',
      one: '1 request',
    );
    return '$_temp0 · $retried recovered on retry · $failed failed · $cancelled cancelled';
  }

  @override
  String get usageIncomplete => 'Missing or unreadable records';

  @override
  String get usageOther => 'Other entries';

  @override
  String routeBodyError(String kind) {
    String _temp0 = intl.Intl.selectLogic(kind, {
      'cancelled': 'Response cancelled',
      'incomplete': 'Incomplete response',
      'other': 'Response failed',
    });
    return '$_temp0';
  }

  @override
  String get byProviderKey => 'By upstream key';

  @override
  String get byDay => 'By day';

  @override
  String get restoreRedactions =>
      'Restore masked values in replies and tool arguments';

  @override
  String get memberWeight => 'Member weight';

  @override
  String get invalidWeight => 'Enter a whole number from 1 to 1000.';

  @override
  String get providers => 'Providers';

  @override
  String get routes => 'Routes';

  @override
  String get groups => 'Route groups';

  @override
  String get gateway => 'Gateway';

  @override
  String get language => 'Language';

  @override
  String get systemLanguage => 'System language';

  @override
  String confirmRemove(String value) {
    return 'Remove $value?';
  }

  @override
  String get cancel => 'Cancel';

  @override
  String get remove => 'Remove';

  @override
  String get save => 'Save';

  @override
  String get webLogin => 'Web sign-in';

  @override
  String get webSignOut => 'Sign out';

  @override
  String get webSwitchAccount => 'Switch account';

  @override
  String get loginHelp =>
      'Complete sign-in in Chrome, then verify the account here.';

  @override
  String get doubaoLoginHelp =>
      'Sign in to Doubao in Chrome, then verify here. The Chrome window will move to the background and keep the session open.';

  @override
  String get doubaoLoginVerified =>
      'Doubao sign-in verified. The Chrome session is running in the background.';

  @override
  String get closeLogin => 'Verify sign-in';

  @override
  String get webLoginVerified => 'Web sign-in verified';

  @override
  String webLoginCatalogWarning(String reason) {
    return 'Sign-in verified. Model refresh failed: $reason';
  }

  @override
  String get chatgptSubscription => 'ChatGPT subscription · Codex';

  @override
  String get chatgptSubscriptionHelp =>
      'Sign in through Codex to use ChatGPT on this device. Named gateway keys cannot use this account.';

  @override
  String get chatgptConnect => 'Connect ChatGPT';

  @override
  String get codexLocalFound => 'ChatGPT sign-in detected in Codex';

  @override
  String get codexLocalAdd => 'Add existing subscription';

  @override
  String get codexLocalLinked => 'Connected to local Codex';

  @override
  String get codexLocalHelp =>
      'Use your Codex ChatGPT quota on this device as the local owner. Disconnecting keeps Codex signed in.';

  @override
  String get codexLocalUnavailable =>
      'The linked account changed or signed out. Sign back in to Codex or disconnect to add the current account.';

  @override
  String get codexLocalMissing =>
      'No ChatGPT sign-in detected. Sign in to Codex and reload, or sign in separately here.';

  @override
  String get codexLocalCheckFailed =>
      'Couldn’t check your Codex sign-in. Reload or sign in separately here.';

  @override
  String get chatgptConnected =>
      'A local Codex profile is configured. Refresh Models to check your current access.';

  @override
  String get chatgptDeviceHelp =>
      'Open the verification address on a device you trust and enter this one-time code. Crabforge will detect when you finish.';

  @override
  String get chatgptBrowserHelp =>
      'Finish signing in on OpenAI’s website. Crabforge will detect when you finish.';

  @override
  String get chatgptUseDeviceCode => 'Use a device code';

  @override
  String get chatgptOpenVerification => 'Open OpenAI sign-in';

  @override
  String get antigravitySubscriptionHelp =>
      'Use your Google account in the official CLI. To use gateway models, select Antigravity CLI in Quick client setup.';

  @override
  String get agyDisconnectProfile => 'Sign out of the previous profile';

  @override
  String get planConsole => 'Open subscription console';

  @override
  String get chatgptCopyUrl => 'Copy verification address';

  @override
  String get chatgptCopyCode => 'Copy device code';

  @override
  String get chatgptDisconnect => 'Sign out';

  @override
  String get mcpAddExecutable => 'Add native executable';

  @override
  String get duplicateGroup => 'This group ID already exists.';

  @override
  String get addProvider => 'Add provider';

  @override
  String get newGroup => 'New group';

  @override
  String get routingTemplates => 'Routing templates';

  @override
  String get templateHelp =>
      'The group follows catalog changes until you edit its members, strategy, rules or classifier.';

  @override
  String get templateName => 'Group name (optional)';

  @override
  String get templateClassifier => 'Classifier';

  @override
  String get templateSmart => 'Route by task complexity';

  @override
  String get templateThrifty => 'Low cost first, upgrade for high reasoning';

  @override
  String get templateSteady => 'Fall back across providers';

  @override
  String get templatePlan => 'Use subscriptions and token plans first';

  @override
  String get templateFast => 'Try the fastest provider first';

  @override
  String get templateEven => 'Rotate providers for the same model';

  @override
  String get templateNeedsProviders =>
      'Add chat models from at least two providers.';

  @override
  String get templateNeedsCheap => 'Add a lower-cost chat model.';

  @override
  String get templateNeedsPlan => 'Add a subscription or token plan.';

  @override
  String get templateNeedsClassifier =>
      'Add a model that supports classification.';

  @override
  String get stopToEdit => 'Stop the gateway to edit its configuration.';

  @override
  String get reload => 'Reload';

  @override
  String get reloadConfig => 'Reload configuration';

  @override
  String providerCount(int count) {
    return 'Providers: $count';
  }

  @override
  String presetCount(int count) {
    return 'Choose from $count API presets or enter a custom base URL.';
  }

  @override
  String get providerHelp =>
      'Add an upstream URL and model ID to enable client requests.';

  @override
  String get providerPresets => 'API providers';

  @override
  String get searchProviders => 'Search configured providers';

  @override
  String get noMatchingProviders => 'No providers match your search.';

  @override
  String providerModelCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count models',
      one: '1 model',
    );
    return '$_temp0';
  }

  @override
  String providerRouting(String id) {
    return 'Route requests through $id';
  }

  @override
  String get webVerifiedStatus => 'Sign-in verified';

  @override
  String get removeProvider => 'Remove provider';

  @override
  String get webProviders => 'Browser proxy';

  @override
  String get directApi => 'Direct API';

  @override
  String get directApiHelp =>
      'Use a provider’s published API for routine gateway traffic. Set up its API credentials and billing separately from a website account.';

  @override
  String get webHelp =>
      'Install Chrome and a matching ChromeDriver. Add a site and verify sign-in, then copy the browser proxy base URL and key from Gateway.';

  @override
  String get webPendingAuthorization =>
      'Doubao, Qwen, and Tencent Yuanbao require provider authorization for consumer web integration.';

  @override
  String get doubaoBrand => 'Doubao';

  @override
  String get qwenBrand => 'Qwen';

  @override
  String get yuanbaoBrand => 'Tencent Yuanbao';

  @override
  String openOfficialWebSite(String site) {
    return 'Open $site website';
  }

  @override
  String get webApiBase => 'Browser proxy base URL';

  @override
  String get copyWebApiBase => 'Copy browser proxy base URL';

  @override
  String get importOfflineModel => 'Import GGUF model';

  @override
  String get localAgent => 'Local agent';

  @override
  String get localAgentSetup =>
      'Choose any skills or a folder the agent may read in this session.';

  @override
  String get localAgentFolder => 'Choose read-only folder';

  @override
  String get localAgentSkillLabel => 'Skills';

  @override
  String get localAgentBegin => 'Start session';

  @override
  String get localAgentReset => 'New session';

  @override
  String get localAgentPrompt => 'Message the local agent';

  @override
  String get localAgentWebModel => 'Web consultation model';

  @override
  String get localAgentWebPrimaryHelp =>
      'This website can receive the conversation and results from the files and skills you allow below.';

  @override
  String get localAgentWebOff => 'Off';

  @override
  String get localAgentWebHelp =>
      'Start a message with /web to send only that question to the selected website.';

  @override
  String get localAgentWebHint => '/web your question';

  @override
  String get agentReview => 'Web review';

  @override
  String get agentReviewGoal => 'Review goal';

  @override
  String get agentReviewExcerpt => 'Code excerpt';

  @override
  String get agentReviewFormat => 'Response format (optional)';

  @override
  String get agentReviewPrivacy =>
      'Check the redacted preview before copying. Submit it yourself in your browser. No browser credentials are read.';

  @override
  String get agentReviewCopy => 'Copy request';

  @override
  String get agentReviewReply => 'Paste the web reply';

  @override
  String get agentReviewImport => 'Import and continue';

  @override
  String get agentReviewSkip => 'Skip web review';

  @override
  String get agentReviewDiscard => 'Discard review';

  @override
  String get agentReviewPause => 'Pause';

  @override
  String get agentReviewResume => 'Retry model';

  @override
  String get agentReviewSaved =>
      'Reply saved locally. Retrying may incur another charge.';

  @override
  String get agentReviewContext =>
      'Encrypted on this device. Continuing sends the brief and session context to the selected model.';

  @override
  String get localAgentSend => 'Send';

  @override
  String get localAgentStop => 'Stop response';

  @override
  String get localAgentOutputLimit => 'The model reached its output limit.';

  @override
  String get localAgentYou => 'You';

  @override
  String get localAgentClose => 'Close session';

  @override
  String get offlineModelId => 'Model ID';

  @override
  String webSite(String value) {
    return '$value Web';
  }

  @override
  String get groupNeedsProvider =>
      'Add a provider and model before creating a route group.';

  @override
  String get groupHelp =>
      'Add members in priority order. On rate limits or server errors, the gateway tries the next member.';

  @override
  String get removeGroup => 'Remove group';

  @override
  String recentAttempts(int count) {
    return 'Recent upstream attempts: $count';
  }

  @override
  String get historyLimit =>
      'Current gateway process · 128 most recent attempts';

  @override
  String get routeAwaiting => 'Awaiting upstream';

  @override
  String get routeCancelled => 'Cancelled before response';

  @override
  String get routeUnknownClient => 'Unknown client';

  @override
  String routeElapsed(int milliseconds) {
    return '$milliseconds ms';
  }

  @override
  String get waiting => 'Waiting for a client request.';

  @override
  String get historyHelp => 'Start the gateway to see route history.';

  @override
  String get running => 'Gateway running';

  @override
  String get stopped => 'Gateway stopped';

  @override
  String get stop => 'Stop gateway';

  @override
  String get start => 'Start gateway';

  @override
  String get keyCopied => 'Gateway key copied';

  @override
  String get copyKey => 'Copy client key';

  @override
  String get networkSettings => 'Network settings';

  @override
  String get browserOrigins => 'Allowed browser origins (one per line)';

  @override
  String get localPeer => 'Local peer ID';

  @override
  String get copyPeer => 'Copy peer ID';

  @override
  String get peerCopied => 'Peer ID copied';

  @override
  String get listenAddress => 'Listen address';

  @override
  String get disabled => 'Disabled';

  @override
  String get trustedPeers => 'Trusted peers';

  @override
  String get clients => 'Client connections';

  @override
  String get clientPicker => 'Client';

  @override
  String get clientAddressPending =>
      'Start the gateway to get this client’s address.';

  @override
  String get clientSettings => 'Client settings';

  @override
  String get clientResources => 'Local resources';

  @override
  String get supportedClients => 'Client profiles';

  @override
  String get noProviderModels => 'No models configured';

  @override
  String get noMatchingAttempts => 'No requests match your search.';

  @override
  String get routeRequests => 'Requests recorded';

  @override
  String get routeInProgress => 'In progress';

  @override
  String get routeAdditionalAttempts => 'Additional attempts';

  @override
  String get routeFailedRequests => 'Failed requests';

  @override
  String get agentRoot => 'Client API root URL';

  @override
  String get copyRoot => 'Copy root URL';

  @override
  String get rootCopied => 'Root URL copied';

  @override
  String get agentHelp =>
      'For Chat Completions and Responses, add /v1 to this URL.';

  @override
  String get tunnel => 'Remote gateway tunnel';

  @override
  String get disconnected => 'Disconnected';

  @override
  String get connect => 'Connect';

  @override
  String get disconnect => 'Disconnect';

  @override
  String get apiBase => 'API base URL';

  @override
  String get copyBase => 'Copy base URL';

  @override
  String get baseCopied => 'API base URL copied';

  @override
  String get changed => 'Provider settings changed. Fetch models again.';

  @override
  String get catalogRefreshInterval => 'Model directory refresh interval';

  @override
  String get catalogAutoInclude =>
      'Automatically include models matching these rules';

  @override
  String modelsRead(int count) {
    return 'Models found: $count. Edit the list before saving.';
  }

  @override
  String get presetLoaded =>
      'Preset models loaded. Adjust the list for your account.';

  @override
  String get editProvider => 'Edit provider';

  @override
  String get searchPresets => 'Search presets by name';

  @override
  String get providerId => 'Provider ID';

  @override
  String get renameProvider => 'Rename provider';

  @override
  String get keyEnv => 'API key environment variable';

  @override
  String get keyHint => 'Optional for local services or Bedrock with AWS IAM';

  @override
  String get resourceRoot => 'Resource root URL';

  @override
  String get modelIds => 'Upstream model IDs, one per line';

  @override
  String get providerFallback =>
      'Fallback models or groups, in order, one per line';

  @override
  String get allowProviderFallback =>
      'Accept fallback requests from other providers';

  @override
  String protocolBase(String value) {
    return '$value base URL';
  }

  @override
  String get catalogUrl => 'Model catalog URL (optional)';

  @override
  String get catalogHint => 'Leave blank for the provider’s default catalog';

  @override
  String get readingModels => 'Loading models';

  @override
  String get readModels => 'Load model catalog';

  @override
  String get requiredField => 'This field is required.';

  @override
  String get createGroup => 'Create route group';

  @override
  String get editGroup => 'Edit route group';

  @override
  String get groupId => 'Route group ID';

  @override
  String get raisePriority => 'Increase priority';

  @override
  String get removeMember => 'Remove member';

  @override
  String get addCandidate => 'Add candidate model';

  @override
  String get connectRemote => 'Connect to remote gateway';

  @override
  String get remoteQuic => 'Remote QUIC address (include /p2p/PeerID)';

  @override
  String get localTunnel => 'Local tunnel listen address';

  @override
  String get tunnelHelp =>
      'Trust this peer ID on the remote gateway. Clients connecting to the local tunnel use the remote gateway key.';

  @override
  String get loopback => 'HTTP loopback address';

  @override
  String get peerListen => 'P2P listen address (blank to disable)';

  @override
  String get allowedPeers => 'Allowed peer IDs, one per line';

  @override
  String get rotateMembers => 'Rotate the first member';
}
