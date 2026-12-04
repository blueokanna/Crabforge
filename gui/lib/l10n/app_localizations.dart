import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:intl/intl.dart' as intl;

import 'app_localizations_de.dart';
import 'app_localizations_en.dart';
import 'app_localizations_es.dart';
import 'app_localizations_fr.dart';
import 'app_localizations_hi.dart';
import 'app_localizations_ja.dart';
import 'app_localizations_ko.dart';
import 'app_localizations_pt.dart';
import 'app_localizations_zh.dart';

// ignore_for_file: type=lint

/// Callers can lookup localized strings with an instance of AppLocalizations
/// returned by `AppLocalizations.of(context)`.
///
/// Applications need to include `AppLocalizations.delegate()` in their app's
/// `localizationDelegates` list, and the locales they support in the app's
/// `supportedLocales` list. For example:
///
/// ```dart
/// import 'l10n/app_localizations.dart';
///
/// return MaterialApp(
///   localizationsDelegates: AppLocalizations.localizationsDelegates,
///   supportedLocales: AppLocalizations.supportedLocales,
///   home: MyApplicationHome(),
/// );
/// ```
///
/// ## Update pubspec.yaml
///
/// Please make sure to update your pubspec.yaml to include the following
/// packages:
///
/// ```yaml
/// dependencies:
///   # Internationalization support.
///   flutter_localizations:
///     sdk: flutter
///   intl: any # Use the pinned version from flutter_localizations
///
///   # Rest of dependencies
/// ```
///
/// ## iOS Applications
///
/// iOS applications define key application metadata, including supported
/// locales, in an Info.plist file that is built into the application bundle.
/// To configure the locales supported by your app, you’ll need to edit this
/// file.
///
/// First, open your project’s ios/Runner.xcworkspace Xcode workspace file.
/// Then, in the Project Navigator, open the Info.plist file under the Runner
/// project’s Runner folder.
///
/// Next, select the Information Property List item, select Add Item from the
/// Editor menu, then select Localizations from the pop-up menu.
///
/// Select and expand the newly-created Localizations item then, for each
/// locale your application supports, add a new item and select the locale
/// you wish to add from the pop-up menu in the Value field. This list should
/// be consistent with the languages listed in the AppLocalizations.supportedLocales
/// property.
abstract class AppLocalizations {
  AppLocalizations(String locale)
    : localeName = intl.Intl.canonicalizedLocale(locale.toString());

  final String localeName;

  static AppLocalizations of(BuildContext context) {
    return Localizations.of<AppLocalizations>(context, AppLocalizations)!;
  }

  static const LocalizationsDelegate<AppLocalizations> delegate =
      _AppLocalizationsDelegate();

  /// A list of this localizations delegate along with the default localizations
  /// delegates.
  ///
  /// Returns a list of localizations delegates containing this delegate along with
  /// GlobalMaterialLocalizations.delegate, GlobalCupertinoLocalizations.delegate,
  /// and GlobalWidgetsLocalizations.delegate.
  ///
  /// Additional delegates can be added by appending to this list in
  /// MaterialApp. This list does not have to be used at all if a custom list
  /// of delegates is preferred or required.
  static const List<LocalizationsDelegate<dynamic>> localizationsDelegates =
      <LocalizationsDelegate<dynamic>>[
        delegate,
        GlobalMaterialLocalizations.delegate,
        GlobalCupertinoLocalizations.delegate,
        GlobalWidgetsLocalizations.delegate,
      ];

  /// A list of this localizations delegate's supported locales.
  static const List<Locale> supportedLocales = <Locale>[
    Locale('de'),
    Locale('en'),
    Locale('es'),
    Locale('fr'),
    Locale('hi'),
    Locale('ja'),
    Locale('ko'),
    Locale('pt'),
    Locale('zh'),
  ];

  /// No description provided for @subscriptionUsage.
  ///
  /// In en, this message translates to:
  /// **'Subscription usage'**
  String get subscriptionUsage;

  /// No description provided for @registerSubscriptionPlugin.
  ///
  /// In en, this message translates to:
  /// **'Register subscription plugin'**
  String get registerSubscriptionPlugin;

  /// No description provided for @connectCopilot.
  ///
  /// In en, this message translates to:
  /// **'Connect GitHub Copilot'**
  String get connectCopilot;

  /// No description provided for @copilotAdapterFile.
  ///
  /// In en, this message translates to:
  /// **'Select the Crabforge Copilot adapter'**
  String get copilotAdapterFile;

  /// No description provided for @copilotRuntimeFile.
  ///
  /// In en, this message translates to:
  /// **'Select the official Copilot runtime executable'**
  String get copilotRuntimeFile;

  /// No description provided for @subscriptionPluginTrust.
  ///
  /// In en, this message translates to:
  /// **'Register only a local executable you trust.'**
  String get subscriptionPluginTrust;

  /// No description provided for @subscriptionPluginBrowser.
  ///
  /// In en, this message translates to:
  /// **'Complete sign-in in your browser.'**
  String get subscriptionPluginBrowser;

  /// No description provided for @subscriptionQuotaUnknown.
  ///
  /// In en, this message translates to:
  /// **'Remaining quota unavailable'**
  String get subscriptionQuotaUnknown;

  /// No description provided for @subscriptionAccountUnavailable.
  ///
  /// In en, this message translates to:
  /// **'Account status unavailable'**
  String get subscriptionAccountUnavailable;

  /// No description provided for @providerAdvanced.
  ///
  /// In en, this message translates to:
  /// **'Advanced settings'**
  String get providerAdvanced;

  /// No description provided for @providerProtocol.
  ///
  /// In en, this message translates to:
  /// **'API protocol'**
  String get providerProtocol;

  /// No description provided for @providerApiKey.
  ///
  /// In en, this message translates to:
  /// **'API key (optional)'**
  String get providerApiKey;

  /// No description provided for @invalidProviderApiKey.
  ///
  /// In en, this message translates to:
  /// **'Enter up to 4096 printable ASCII characters without spaces.'**
  String get invalidProviderApiKey;

  /// No description provided for @customProvider.
  ///
  /// In en, this message translates to:
  /// **'Custom provider'**
  String get customProvider;

  /// No description provided for @providerApiKeyHelp.
  ///
  /// In en, this message translates to:
  /// **'Stored in Crabforge’s local data folder. Leave blank to keep the current credential.'**
  String get providerApiKeyHelp;

  /// No description provided for @quickClientSetup.
  ///
  /// In en, this message translates to:
  /// **'Quick client setup'**
  String get quickClientSetup;

  /// No description provided for @quickClientSetupHelp.
  ///
  /// In en, this message translates to:
  /// **'Choose a detected client to see a recommended provider and connect it to this gateway.'**
  String get quickClientSetupHelp;

  /// No description provided for @clientCliReady.
  ///
  /// In en, this message translates to:
  /// **'CLI found'**
  String get clientCliReady;

  /// No description provided for @clientAppReady.
  ///
  /// In en, this message translates to:
  /// **'Desktop app found'**
  String get clientAppReady;

  /// No description provided for @clientProfileFound.
  ///
  /// In en, this message translates to:
  /// **'Local profile found'**
  String get clientProfileFound;

  /// No description provided for @clientNotDetected.
  ///
  /// In en, this message translates to:
  /// **'CLI not detected'**
  String get clientNotDetected;

  /// No description provided for @clientInstallGuide.
  ///
  /// In en, this message translates to:
  /// **'Installation guide'**
  String get clientInstallGuide;

  /// No description provided for @subscriptionCliMissing.
  ///
  /// In en, this message translates to:
  /// **'The official CLI was not found. Install it, then select Reload to connect your account.'**
  String get subscriptionCliMissing;

  /// No description provided for @configureProvider.
  ///
  /// In en, this message translates to:
  /// **'Configure {name}'**
  String configureProvider(String name);

  /// No description provided for @copyLaunchCommand.
  ///
  /// In en, this message translates to:
  /// **'Copy launch command'**
  String get copyLaunchCommand;

  /// No description provided for @clientLaunchHelp.
  ///
  /// In en, this message translates to:
  /// **'Start the gateway, then run the copied command in your project.'**
  String get clientLaunchHelp;

  /// No description provided for @clientFixedPort.
  ///
  /// In en, this message translates to:
  /// **'Set a fixed listen port in Gateway to configure clients or copy launch commands.'**
  String get clientFixedPort;

  /// No description provided for @configureClient.
  ///
  /// In en, this message translates to:
  /// **'Write client configuration'**
  String get configureClient;

  /// No description provided for @configureClientHelp.
  ///
  /// In en, this message translates to:
  /// **'Add the gateway address and model catalog to the client’s configuration. You can use the default location or choose an existing file.'**
  String get configureClientHelp;

  /// No description provided for @chooseClientConfig.
  ///
  /// In en, this message translates to:
  /// **'Choose file'**
  String get chooseClientConfig;

  /// No description provided for @openCodeConfigured.
  ///
  /// In en, this message translates to:
  /// **'In OpenCode, run /reload, then use /connect to enter the gateway key and /models to select a Crabforge model.'**
  String get openCodeConfigured;

  /// No description provided for @harnessConfigured.
  ///
  /// In en, this message translates to:
  /// **'Set the gateway key in CRABFORGE_API_KEY for settings.yaml or CRABFORGE_GATEWAY_KEY for a Cordis patch, then reopen DeepSeek Harness.'**
  String get harnessConfigured;

  /// No description provided for @shellClientConfigured.
  ///
  /// In en, this message translates to:
  /// **'Run the copied command in your terminal to open this configuration with the gateway key.'**
  String get shellClientConfigured;

  /// No description provided for @clientCommandCopied.
  ///
  /// In en, this message translates to:
  /// **'Launch command copied'**
  String get clientCommandCopied;

  /// No description provided for @clientConnectionSettings.
  ///
  /// In en, this message translates to:
  /// **'Connection settings'**
  String get clientConnectionSettings;

  /// No description provided for @harnessSetupHelp.
  ///
  /// In en, this message translates to:
  /// **'In DeepSeek Harness, open Settings, Models, then Add a custom provider. Use the provider ID, base URL, protocol and model ID below, then paste the Crabforge client key.'**
  String get harnessSetupHelp;

  /// No description provided for @workBuddySetupHelp.
  ///
  /// In en, this message translates to:
  /// **'In WorkBuddy, open Settings, Models, then Add Model and choose Custom. Enable Custom Protocol in Advanced Settings, then paste the endpoint, exact model ID and Crabforge client key. Enable tool calling for agent tasks.'**
  String get workBuddySetupHelp;

  /// No description provided for @harnessGatewayHelp.
  ///
  /// In en, this message translates to:
  /// **'Start the gateway to copy its client key.'**
  String get harnessGatewayHelp;

  /// No description provided for @accountUsage.
  ///
  /// In en, this message translates to:
  /// **'Accounts and balances'**
  String get accountUsage;

  /// No description provided for @agyUsageHelp.
  ///
  /// In en, this message translates to:
  /// **'In the signed-in Antigravity CLI, use /usage for model quotas and reset times, or /credits for your AI credit balance.'**
  String get agyUsageHelp;

  /// No description provided for @agyOpenCli.
  ///
  /// In en, this message translates to:
  /// **'Open Antigravity CLI'**
  String get agyOpenCli;

  /// No description provided for @agyLaunchFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not open a terminal. Run agy in your terminal, then enter /usage.'**
  String get agyLaunchFailed;

  /// No description provided for @usageRefresh.
  ///
  /// In en, this message translates to:
  /// **'Refresh usage'**
  String get usageRefresh;

  /// No description provided for @usageApiBlocked.
  ///
  /// In en, this message translates to:
  /// **'The provider reported insufficient balance for API requests.'**
  String get usageApiBlocked;

  /// No description provided for @usageApiBalance.
  ///
  /// In en, this message translates to:
  /// **'API balance'**
  String get usageApiBalance;

  /// No description provided for @extensions.
  ///
  /// In en, this message translates to:
  /// **'Extensions'**
  String get extensions;

  /// No description provided for @privacyGuard.
  ///
  /// In en, this message translates to:
  /// **'Rust privacy hook'**
  String get privacyGuard;

  /// No description provided for @privacyGuardHelp.
  ///
  /// In en, this message translates to:
  /// **'Blocks recognized secrets and email addresses in prompts. Requires crabforge-cli on the client’s PATH.'**
  String get privacyGuardHelp;

  /// No description provided for @requestRedaction.
  ///
  /// In en, this message translates to:
  /// **'Redact outgoing requests'**
  String get requestRedaction;

  /// No description provided for @requestRedactionHelp.
  ///
  /// In en, this message translates to:
  /// **'Mask common API keys, bearer tokens, private keys and email addresses in JSON before forwarding. Multipart uploads are disabled while redaction is on.'**
  String get requestRedactionHelp;

  /// No description provided for @requestRedactionRunning.
  ///
  /// In en, this message translates to:
  /// **'Stop the gateway to change redaction settings.'**
  String get requestRedactionRunning;

  /// No description provided for @noSubscriptionUsage.
  ///
  /// In en, this message translates to:
  /// **'No usage windows were reported for this key.'**
  String get noSubscriptionUsage;

  /// No description provided for @quotaUsed.
  ///
  /// In en, this message translates to:
  /// **'{amount} used'**
  String quotaUsed(String amount);

  /// No description provided for @quotaBalance.
  ///
  /// In en, this message translates to:
  /// **'Remaining balance: {amount}'**
  String quotaBalance(String amount);

  /// No description provided for @quotaReset.
  ///
  /// In en, this message translates to:
  /// **'Resets {time}'**
  String quotaReset(String time);

  /// No description provided for @quotaSeparate.
  ///
  /// In en, this message translates to:
  /// **'Separate allowance or overage billing'**
  String get quotaSeparate;

  /// No description provided for @quotaWindow.
  ///
  /// In en, this message translates to:
  /// **'{kind, select, allowance {Allowance} month {Month} session {Session limit} extra {Extra usage} monthly {Monthly credits} purchased {Purchased credits} free {Free credits} credits {credits} videos {videos} other {Allowance}}'**
  String quotaWindow(String kind);

  /// No description provided for @quotaDuration.
  ///
  /// In en, this message translates to:
  /// **'{unit, select, days {{amount} d} hours {{amount} h} other {{amount} min}}'**
  String quotaDuration(String unit, String amount);

  /// No description provided for @memorySync.
  ///
  /// In en, this message translates to:
  /// **'WebDAV memory sync'**
  String get memorySync;

  /// No description provided for @memorySyncUrl.
  ///
  /// In en, this message translates to:
  /// **'WebDAV collection or backup URL'**
  String get memorySyncUrl;

  /// No description provided for @memorySyncUser.
  ///
  /// In en, this message translates to:
  /// **'WebDAV username (optional)'**
  String get memorySyncUser;

  /// No description provided for @memorySyncPassword.
  ///
  /// In en, this message translates to:
  /// **'WebDAV password'**
  String get memorySyncPassword;

  /// No description provided for @memorySyncPassphrase.
  ///
  /// In en, this message translates to:
  /// **'Backup passphrase'**
  String get memorySyncPassphrase;

  /// No description provided for @memorySyncPreview.
  ///
  /// In en, this message translates to:
  /// **'Preview'**
  String get memorySyncPreview;

  /// No description provided for @memorySyncApply.
  ///
  /// In en, this message translates to:
  /// **'Apply sync'**
  String get memorySyncApply;

  /// No description provided for @memorySyncComplete.
  ///
  /// In en, this message translates to:
  /// **'Sync complete'**
  String get memorySyncComplete;

  /// No description provided for @memorySyncChanges.
  ///
  /// In en, this message translates to:
  /// **'Download {downloaded} · Update {updated} · Remove {removed} · Upload {uploaded}'**
  String memorySyncChanges(
    String downloaded,
    String updated,
    String removed,
    String uploaded,
  );

  /// No description provided for @memoryTidy.
  ///
  /// In en, this message translates to:
  /// **'Nightly memory tidy'**
  String get memoryTidy;

  /// No description provided for @memoryTidyHelp.
  ///
  /// In en, this message translates to:
  /// **'When enabled, the gateway starts the tidy after 3:00 AM local time. It sends saved memories to the selected model route to find duplicates and stale notes. Handwritten and pinned memories are protected.'**
  String get memoryTidyHelp;

  /// No description provided for @memoryTidyRun.
  ///
  /// In en, this message translates to:
  /// **'Tidy now'**
  String get memoryTidyRun;

  /// No description provided for @memoryTidyUndo.
  ///
  /// In en, this message translates to:
  /// **'Undo last tidy'**
  String get memoryTidyUndo;

  /// No description provided for @memoryTidyChanged.
  ///
  /// In en, this message translates to:
  /// **'Memories changed ({count})'**
  String memoryTidyChanged(String count);

  /// No description provided for @memoryTidyRestored.
  ///
  /// In en, this message translates to:
  /// **'Changes undone ({count})'**
  String memoryTidyRestored(String count);

  /// No description provided for @interfaceFont.
  ///
  /// In en, this message translates to:
  /// **'Interface font'**
  String get interfaceFont;

  /// No description provided for @importSlashCommands.
  ///
  /// In en, this message translates to:
  /// **'Import slash commands'**
  String get importSlashCommands;

  /// No description provided for @commandImportSource.
  ///
  /// In en, this message translates to:
  /// **'Markdown or TOML file, local folder, or Git URL'**
  String get commandImportSource;

  /// No description provided for @commandChooseFile.
  ///
  /// In en, this message translates to:
  /// **'Choose command file'**
  String get commandChooseFile;

  /// No description provided for @projectHookAssignment.
  ///
  /// In en, this message translates to:
  /// **'Edit project hook assignment'**
  String get projectHookAssignment;

  /// No description provided for @sharedSubagents.
  ///
  /// In en, this message translates to:
  /// **'Shared subagents'**
  String get sharedSubagents;

  /// No description provided for @importSubagents.
  ///
  /// In en, this message translates to:
  /// **'Import subagents'**
  String get importSubagents;

  /// No description provided for @subagentImportSource.
  ///
  /// In en, this message translates to:
  /// **'Markdown file, local folder, or Git URL'**
  String get subagentImportSource;

  /// No description provided for @subagentChooseFile.
  ///
  /// In en, this message translates to:
  /// **'Choose Markdown file'**
  String get subagentChooseFile;

  /// No description provided for @subagentChooseFolder.
  ///
  /// In en, this message translates to:
  /// **'Choose source folder'**
  String get subagentChooseFolder;

  /// No description provided for @subagentScanSource.
  ///
  /// In en, this message translates to:
  /// **'Scan source'**
  String get subagentScanSource;

  /// No description provided for @subagentImportTruncated.
  ///
  /// In en, this message translates to:
  /// **'Only part of this source was scanned. Choose a smaller folder to see more files.'**
  String get subagentImportTruncated;

  /// No description provided for @subagentImportStatus.
  ///
  /// In en, this message translates to:
  /// **'{status, select, update{Update available} unchanged{Already imported} edited{Local edits kept} other{}}'**
  String subagentImportStatus(String status);

  /// No description provided for @findNativeResources.
  ///
  /// In en, this message translates to:
  /// **'Find existing files'**
  String get findNativeResources;

  /// No description provided for @noNativeResources.
  ///
  /// In en, this message translates to:
  /// **'No existing files found'**
  String get noNativeResources;

  /// No description provided for @nativeResourceScanLimit.
  ///
  /// In en, this message translates to:
  /// **'Showing the first 512 files found.'**
  String get nativeResourceScanLimit;

  /// No description provided for @adoptResourceDetails.
  ///
  /// In en, this message translates to:
  /// **'Crabforge will manage this file at its current location. Unassigning the client can remove the unchanged file.'**
  String get adoptResourceDetails;

  /// No description provided for @agentSubagents.
  ///
  /// In en, this message translates to:
  /// **'Subagents'**
  String get agentSubagents;

  /// No description provided for @agentCommands.
  ///
  /// In en, this message translates to:
  /// **'Slash commands'**
  String get agentCommands;

  /// No description provided for @addSubagent.
  ///
  /// In en, this message translates to:
  /// **'Add subagent'**
  String get addSubagent;

  /// No description provided for @addSlashCommand.
  ///
  /// In en, this message translates to:
  /// **'Add slash command'**
  String get addSlashCommand;

  /// No description provided for @resourceUserScope.
  ///
  /// In en, this message translates to:
  /// **'User profiles'**
  String get resourceUserScope;

  /// No description provided for @noAgentResources.
  ///
  /// In en, this message translates to:
  /// **'No entries saved'**
  String get noAgentResources;

  /// No description provided for @resourcePlacements.
  ///
  /// In en, this message translates to:
  /// **'Publication details'**
  String get resourcePlacements;

  /// No description provided for @agentResourceName.
  ///
  /// In en, this message translates to:
  /// **'Name'**
  String get agentResourceName;

  /// No description provided for @agentResourceDescription.
  ///
  /// In en, this message translates to:
  /// **'Description'**
  String get agentResourceDescription;

  /// No description provided for @agentResourcePrompt.
  ///
  /// In en, this message translates to:
  /// **'Prompt'**
  String get agentResourcePrompt;

  /// No description provided for @resourceSkillNames.
  ///
  /// In en, this message translates to:
  /// **'Skill names, one per line'**
  String get resourceSkillNames;

  /// No description provided for @resourceMcpNames.
  ///
  /// In en, this message translates to:
  /// **'MCP server names, one per line'**
  String get resourceMcpNames;

  /// No description provided for @commandArgumentHelp.
  ///
  /// In en, this message translates to:
  /// **'Use \$ARGUMENTS for all arguments and \$1, \$2, … for individual arguments in compatible clients.'**
  String get commandArgumentHelp;

  /// No description provided for @agentHooks.
  ///
  /// In en, this message translates to:
  /// **'Hooks'**
  String get agentHooks;

  /// No description provided for @addHook.
  ///
  /// In en, this message translates to:
  /// **'Add hook'**
  String get addHook;

  /// No description provided for @editHook.
  ///
  /// In en, this message translates to:
  /// **'Edit hook'**
  String get editHook;

  /// No description provided for @adoptHook.
  ///
  /// In en, this message translates to:
  /// **'Adopt hook'**
  String get adoptHook;

  /// No description provided for @noHooks.
  ///
  /// In en, this message translates to:
  /// **'No hooks saved'**
  String get noHooks;

  /// No description provided for @installedHooks.
  ///
  /// In en, this message translates to:
  /// **'Hooks in client settings'**
  String get installedHooks;

  /// No description provided for @removeInstalledHook.
  ///
  /// In en, this message translates to:
  /// **'Remove installed hook'**
  String get removeInstalledHook;

  /// No description provided for @hookBackups.
  ///
  /// In en, this message translates to:
  /// **'Hook backups'**
  String get hookBackups;

  /// No description provided for @restoreHookBackup.
  ///
  /// In en, this message translates to:
  /// **'Restore hook backup'**
  String get restoreHookBackup;

  /// No description provided for @hookBackupRestored.
  ///
  /// In en, this message translates to:
  /// **'Restored'**
  String get hookBackupRestored;

  /// No description provided for @hookBackupChanged.
  ///
  /// In en, this message translates to:
  /// **'Client settings have changed'**
  String get hookBackupChanged;

  /// No description provided for @hookBackupUnavailable.
  ///
  /// In en, this message translates to:
  /// **'Original profile or file unavailable'**
  String get hookBackupUnavailable;

  /// No description provided for @hookName.
  ///
  /// In en, this message translates to:
  /// **'Hook name'**
  String get hookName;

  /// No description provided for @hookDescription.
  ///
  /// In en, this message translates to:
  /// **'Description (optional)'**
  String get hookDescription;

  /// No description provided for @hookEvent.
  ///
  /// In en, this message translates to:
  /// **'Event'**
  String get hookEvent;

  /// No description provided for @hookMatcher.
  ///
  /// In en, this message translates to:
  /// **'Matcher'**
  String get hookMatcher;

  /// No description provided for @hookAllTools.
  ///
  /// In en, this message translates to:
  /// **'All tools'**
  String get hookAllTools;

  /// No description provided for @hookShellTool.
  ///
  /// In en, this message translates to:
  /// **'Shell commands'**
  String get hookShellTool;

  /// No description provided for @hookEditTool.
  ///
  /// In en, this message translates to:
  /// **'File edits'**
  String get hookEditTool;

  /// No description provided for @hookCommand.
  ///
  /// In en, this message translates to:
  /// **'Command run by the client'**
  String get hookCommand;

  /// No description provided for @hookTimeout.
  ///
  /// In en, this message translates to:
  /// **'Timeout in seconds (optional)'**
  String get hookTimeout;

  /// No description provided for @hookTurnEnd.
  ///
  /// In en, this message translates to:
  /// **'End of turn'**
  String get hookTurnEnd;

  /// No description provided for @hookAfterTool.
  ///
  /// In en, this message translates to:
  /// **'After tool use'**
  String get hookAfterTool;

  /// No description provided for @hookBeforeTool.
  ///
  /// In en, this message translates to:
  /// **'Before tool use'**
  String get hookBeforeTool;

  /// No description provided for @hookPrompt.
  ///
  /// In en, this message translates to:
  /// **'Prompt submitted'**
  String get hookPrompt;

  /// No description provided for @hookSessionStart.
  ///
  /// In en, this message translates to:
  /// **'Session start'**
  String get hookSessionStart;

  /// No description provided for @hookExisting.
  ///
  /// In en, this message translates to:
  /// **'Matching hook already exists'**
  String get hookExisting;

  /// No description provided for @hookConflict.
  ///
  /// In en, this message translates to:
  /// **'Existing hooks kept'**
  String get hookConflict;

  /// No description provided for @agentEnvironment.
  ///
  /// In en, this message translates to:
  /// **'Environment variables'**
  String get agentEnvironment;

  /// No description provided for @noEnvironmentVariables.
  ///
  /// In en, this message translates to:
  /// **'No variables saved'**
  String get noEnvironmentVariables;

  /// No description provided for @addVariable.
  ///
  /// In en, this message translates to:
  /// **'Add variable'**
  String get addVariable;

  /// No description provided for @editVariable.
  ///
  /// In en, this message translates to:
  /// **'Edit variable'**
  String get editVariable;

  /// No description provided for @variableName.
  ///
  /// In en, this message translates to:
  /// **'Variable name'**
  String get variableName;

  /// No description provided for @variableValue.
  ///
  /// In en, this message translates to:
  /// **'Value'**
  String get variableValue;

  /// No description provided for @showVariableValue.
  ///
  /// In en, this message translates to:
  /// **'Show value'**
  String get showVariableValue;

  /// No description provided for @hideVariableValue.
  ///
  /// In en, this message translates to:
  /// **'Hide value'**
  String get hideVariableValue;

  /// No description provided for @nativeVariableExists.
  ///
  /// In en, this message translates to:
  /// **'Already set'**
  String get nativeVariableExists;

  /// No description provided for @nativeVariableConflict.
  ///
  /// In en, this message translates to:
  /// **'Existing value kept'**
  String get nativeVariableConflict;

  /// No description provided for @memoryLibrary.
  ///
  /// In en, this message translates to:
  /// **'Memory'**
  String get memoryLibrary;

  /// No description provided for @agentRules.
  ///
  /// In en, this message translates to:
  /// **'Rules'**
  String get agentRules;

  /// No description provided for @agentSkills.
  ///
  /// In en, this message translates to:
  /// **'Skills'**
  String get agentSkills;

  /// No description provided for @importSkill.
  ///
  /// In en, this message translates to:
  /// **'Import skill'**
  String get importSkill;

  /// No description provided for @applySkills.
  ///
  /// In en, this message translates to:
  /// **'Apply skills'**
  String get applySkills;

  /// No description provided for @noSkills.
  ///
  /// In en, this message translates to:
  /// **'No skills imported'**
  String get noSkills;

  /// No description provided for @editSkill.
  ///
  /// In en, this message translates to:
  /// **'Edit skill assignments'**
  String get editSkill;

  /// No description provided for @skillSourceFolder.
  ///
  /// In en, this message translates to:
  /// **'Local folder or Git URL'**
  String get skillSourceFolder;

  /// No description provided for @checkSkillUpdate.
  ///
  /// In en, this message translates to:
  /// **'Check for updates'**
  String get checkSkillUpdate;

  /// No description provided for @browseRepositorySkills.
  ///
  /// In en, this message translates to:
  /// **'Browse source skills'**
  String get browseRepositorySkills;

  /// No description provided for @noRepositorySkills.
  ///
  /// In en, this message translates to:
  /// **'No additional skills found in this source.'**
  String get noRepositorySkills;

  /// No description provided for @dismissSkillCandidate.
  ///
  /// In en, this message translates to:
  /// **'Set skill aside'**
  String get dismissSkillCandidate;

  /// No description provided for @skillUpToDate.
  ///
  /// In en, this message translates to:
  /// **'The skill files are current.'**
  String get skillUpToDate;

  /// No description provided for @skillUpdateAvailable.
  ///
  /// In en, this message translates to:
  /// **'New skill files are available. Use Reimport files to apply them.'**
  String get skillUpdateAvailable;

  /// No description provided for @skillRemovedUpstream.
  ///
  /// In en, this message translates to:
  /// **'The selected folder no longer contains SKILL.md.'**
  String get skillRemovedUpstream;

  /// No description provided for @installedSkills.
  ///
  /// In en, this message translates to:
  /// **'Installed skills'**
  String get installedSkills;

  /// No description provided for @adoptSkill.
  ///
  /// In en, this message translates to:
  /// **'Manage in Crabforge'**
  String get adoptSkill;

  /// No description provided for @adoptSkillHint.
  ///
  /// In en, this message translates to:
  /// **'Crabforge will save a copy of these files and manage this folder. Unassigning the skill can remove the unchanged folder.'**
  String get adoptSkillHint;

  /// No description provided for @mcpLibrary.
  ///
  /// In en, this message translates to:
  /// **'MCP library'**
  String get mcpLibrary;

  /// No description provided for @assignMcpServer.
  ///
  /// In en, this message translates to:
  /// **'Assign to this project'**
  String get assignMcpServer;

  /// No description provided for @unassignMcpServer.
  ///
  /// In en, this message translates to:
  /// **'Unassign from this project'**
  String get unassignMcpServer;

  /// No description provided for @syncMcpLibrary.
  ///
  /// In en, this message translates to:
  /// **'Sync assignments'**
  String get syncMcpLibrary;

  /// No description provided for @refreshSkill.
  ///
  /// In en, this message translates to:
  /// **'Reimport files'**
  String get refreshSkill;

  /// No description provided for @projectMcp.
  ///
  /// In en, this message translates to:
  /// **'Project MCP'**
  String get projectMcp;

  /// No description provided for @addMcpServer.
  ///
  /// In en, this message translates to:
  /// **'Add MCP server'**
  String get addMcpServer;

  /// No description provided for @editMcpServer.
  ///
  /// In en, this message translates to:
  /// **'Edit MCP server'**
  String get editMcpServer;

  /// No description provided for @noMcpServers.
  ///
  /// In en, this message translates to:
  /// **'No MCP servers configured'**
  String get noMcpServers;

  /// No description provided for @mcpServerName.
  ///
  /// In en, this message translates to:
  /// **'Server name'**
  String get mcpServerName;

  /// No description provided for @addRule.
  ///
  /// In en, this message translates to:
  /// **'Add rule'**
  String get addRule;

  /// No description provided for @editRule.
  ///
  /// In en, this message translates to:
  /// **'Edit rule'**
  String get editRule;

  /// No description provided for @syncRules.
  ///
  /// In en, this message translates to:
  /// **'Apply rules'**
  String get syncRules;

  /// No description provided for @noRules.
  ///
  /// In en, this message translates to:
  /// **'No rules saved'**
  String get noRules;

  /// No description provided for @ruleName.
  ///
  /// In en, this message translates to:
  /// **'Rule name'**
  String get ruleName;

  /// No description provided for @ruleBody.
  ///
  /// In en, this message translates to:
  /// **'Markdown instructions'**
  String get ruleBody;

  /// No description provided for @rulePaths.
  ///
  /// In en, this message translates to:
  /// **'Path patterns (optional, one per line)'**
  String get rulePaths;

  /// No description provided for @ruleRequired.
  ///
  /// In en, this message translates to:
  /// **'This field is required.'**
  String get ruleRequired;

  /// No description provided for @ruleStatus.
  ///
  /// In en, this message translates to:
  /// **'{value, select, applied{Applied} pending{Pending} removed{Removed} conflict{Existing file kept} other{Could not apply}}'**
  String ruleStatus(String value);

  /// No description provided for @agentSessions.
  ///
  /// In en, this message translates to:
  /// **'Local sessions'**
  String get agentSessions;

  /// No description provided for @allAgents.
  ///
  /// In en, this message translates to:
  /// **'All agents'**
  String get allAgents;

  /// No description provided for @noAgentSessions.
  ///
  /// In en, this message translates to:
  /// **'No local sessions found'**
  String get noAgentSessions;

  /// No description provided for @unreadableSessions.
  ///
  /// In en, this message translates to:
  /// **'Unreadable session files ({count})'**
  String unreadableSessions(int count);

  /// No description provided for @copySessionId.
  ///
  /// In en, this message translates to:
  /// **'Copy session ID'**
  String get copySessionId;

  /// No description provided for @sessionWorkingFolder.
  ///
  /// In en, this message translates to:
  /// **'Working folder'**
  String get sessionWorkingFolder;

  /// No description provided for @sessionProfileFolder.
  ///
  /// In en, this message translates to:
  /// **'Profile folder'**
  String get sessionProfileFolder;

  /// No description provided for @distillTitle.
  ///
  /// In en, this message translates to:
  /// **'Extract memories'**
  String get distillTitle;

  /// No description provided for @distillPreview.
  ///
  /// In en, this message translates to:
  /// **'Review the user messages below before sending them to the selected model route. New memories will be saved for review.'**
  String get distillPreview;

  /// No description provided for @distillSend.
  ///
  /// In en, this message translates to:
  /// **'Send to model'**
  String get distillSend;

  /// No description provided for @distillEmpty.
  ///
  /// In en, this message translates to:
  /// **'No new memory candidates were found.'**
  String get distillEmpty;

  /// No description provided for @memorySourceQuote.
  ///
  /// In en, this message translates to:
  /// **'Quote from the session'**
  String get memorySourceQuote;

  /// No description provided for @agentInstructions.
  ///
  /// In en, this message translates to:
  /// **'User instructions'**
  String get agentInstructions;

  /// No description provided for @agentMemoryDigest.
  ///
  /// In en, this message translates to:
  /// **'User memory'**
  String get agentMemoryDigest;

  /// No description provided for @agentMemoryDigestHelp.
  ///
  /// In en, this message translates to:
  /// **'Publishing writes global memory and this agent’s memory to its user instructions.'**
  String get agentMemoryDigestHelp;

  /// No description provided for @autoPublishAgentMemory.
  ///
  /// In en, this message translates to:
  /// **'Publish memory daily'**
  String get autoPublishAgentMemory;

  /// No description provided for @autoPublishAgentMemoryHelp.
  ///
  /// In en, this message translates to:
  /// **'Refresh the digest of active memories in this file while the gateway runs.'**
  String get autoPublishAgentMemoryHelp;

  /// No description provided for @agentMemoryDigestEmpty.
  ///
  /// In en, this message translates to:
  /// **'There are no active global or agent memories to publish.'**
  String get agentMemoryDigestEmpty;

  /// No description provided for @projectMemory.
  ///
  /// In en, this message translates to:
  /// **'Project memory'**
  String get projectMemory;

  /// No description provided for @publishMemory.
  ///
  /// In en, this message translates to:
  /// **'Publish digest'**
  String get publishMemory;

  /// No description provided for @projectMemoryHelp.
  ///
  /// In en, this message translates to:
  /// **'Publishing writes the digest to this project’s instructions. Anyone with access to the file can read it.'**
  String get projectMemoryHelp;

  /// No description provided for @projectMemoryEmpty.
  ///
  /// In en, this message translates to:
  /// **'This project has no active memories to publish.'**
  String get projectMemoryEmpty;

  /// No description provided for @searchMemories.
  ///
  /// In en, this message translates to:
  /// **'Search memories'**
  String get searchMemories;

  /// No description provided for @unreadableMemories.
  ///
  /// In en, this message translates to:
  /// **'Unreadable memory files'**
  String get unreadableMemories;

  /// No description provided for @noMemoriesFound.
  ///
  /// In en, this message translates to:
  /// **'No matching memories'**
  String get noMemoriesFound;

  /// No description provided for @addMemory.
  ///
  /// In en, this message translates to:
  /// **'Add memory'**
  String get addMemory;

  /// No description provided for @editMemory.
  ///
  /// In en, this message translates to:
  /// **'Edit memory'**
  String get editMemory;

  /// No description provided for @memoryScope.
  ///
  /// In en, this message translates to:
  /// **'Scope'**
  String get memoryScope;

  /// No description provided for @memoryTags.
  ///
  /// In en, this message translates to:
  /// **'Tags, one per line'**
  String get memoryTags;

  /// No description provided for @memoryWhy.
  ///
  /// In en, this message translates to:
  /// **'Reason (optional)'**
  String get memoryWhy;

  /// No description provided for @memoryKindLabel.
  ///
  /// In en, this message translates to:
  /// **'Kind'**
  String get memoryKindLabel;

  /// No description provided for @memoryStateLabel.
  ///
  /// In en, this message translates to:
  /// **'Status'**
  String get memoryStateLabel;

  /// No description provided for @pinMemory.
  ///
  /// In en, this message translates to:
  /// **'Pin memory'**
  String get pinMemory;

  /// No description provided for @memoryKind.
  ///
  /// In en, this message translates to:
  /// **'{value, select, profile{Profile} preference{Preference} rule{Rule} reference{Reference} fact{Fact} procedure{Procedure} episode{Episode} other{Kind}}'**
  String memoryKind(String value);

  /// No description provided for @memoryState.
  ///
  /// In en, this message translates to:
  /// **'{value, select, active{Active} candidate{Candidate} archived{Archived} superseded{Superseded} other{All statuses}}'**
  String memoryState(String value);

  /// No description provided for @projectInstructions.
  ///
  /// In en, this message translates to:
  /// **'Project instructions'**
  String get projectInstructions;

  /// No description provided for @projectFolder.
  ///
  /// In en, this message translates to:
  /// **'Project folder'**
  String get projectFolder;

  /// No description provided for @openProject.
  ///
  /// In en, this message translates to:
  /// **'Open project'**
  String get openProject;

  /// No description provided for @restoreInstructions.
  ///
  /// In en, this message translates to:
  /// **'Restore previous version'**
  String get restoreInstructions;

  /// No description provided for @relayFallback.
  ///
  /// In en, this message translates to:
  /// **'Fallback relay circuit address (optional)'**
  String get relayFallback;

  /// No description provided for @listView.
  ///
  /// In en, this message translates to:
  /// **'List view'**
  String get listView;

  /// No description provided for @gridView.
  ///
  /// In en, this message translates to:
  /// **'Grid view'**
  String get gridView;

  /// No description provided for @gatewayProtocol.
  ///
  /// In en, this message translates to:
  /// **'Gateway protocol'**
  String get gatewayProtocol;

  /// No description provided for @nativeModelProtocol.
  ///
  /// In en, this message translates to:
  /// **'Use each model’s native protocol'**
  String get nativeModelProtocol;

  /// No description provided for @roleModels.
  ///
  /// In en, this message translates to:
  /// **'Role models'**
  String get roleModels;

  /// No description provided for @roleModelId.
  ///
  /// In en, this message translates to:
  /// **'Model ID'**
  String get roleModelId;

  /// No description provided for @resetRole.
  ///
  /// In en, this message translates to:
  /// **'Reset role'**
  String get resetRole;

  /// No description provided for @syncModelCatalog.
  ///
  /// In en, this message translates to:
  /// **'Sync model catalog'**
  String get syncModelCatalog;

  /// No description provided for @thinkingLevels.
  ///
  /// In en, this message translates to:
  /// **'Thinking levels'**
  String get thinkingLevels;

  /// No description provided for @sessionThinking.
  ///
  /// In en, this message translates to:
  /// **'Session thinking level'**
  String get sessionThinking;

  /// No description provided for @thinkingAuto.
  ///
  /// In en, this message translates to:
  /// **'Automatic'**
  String get thinkingAuto;

  /// No description provided for @thinkingMinimal.
  ///
  /// In en, this message translates to:
  /// **'Minimal'**
  String get thinkingMinimal;

  /// No description provided for @thinkingLow.
  ///
  /// In en, this message translates to:
  /// **'Low'**
  String get thinkingLow;

  /// No description provided for @thinkingMedium.
  ///
  /// In en, this message translates to:
  /// **'Medium'**
  String get thinkingMedium;

  /// No description provided for @thinkingHigh.
  ///
  /// In en, this message translates to:
  /// **'High'**
  String get thinkingHigh;

  /// No description provided for @thinkingExtraHigh.
  ///
  /// In en, this message translates to:
  /// **'Extra high'**
  String get thinkingExtraHigh;

  /// No description provided for @thinkingMax.
  ///
  /// In en, this message translates to:
  /// **'Maximum'**
  String get thinkingMax;

  /// No description provided for @ompProfile.
  ///
  /// In en, this message translates to:
  /// **'Oh My Pi profile'**
  String get ompProfile;

  /// No description provided for @advisorSettings.
  ///
  /// In en, this message translates to:
  /// **'Advisor settings'**
  String get advisorSettings;

  /// No description provided for @advisorReview.
  ///
  /// In en, this message translates to:
  /// **'When to review'**
  String get advisorReview;

  /// No description provided for @advisorWait.
  ///
  /// In en, this message translates to:
  /// **'Pending reviews before waiting'**
  String get advisorWait;

  /// No description provided for @advisorWake.
  ///
  /// In en, this message translates to:
  /// **'Minimum note severity to resume'**
  String get advisorWake;

  /// No description provided for @inheritSetting.
  ///
  /// In en, this message translates to:
  /// **'Use profile default'**
  String get inheritSetting;

  /// No description provided for @everyTurn.
  ///
  /// In en, this message translates to:
  /// **'Every turn'**
  String get everyTurn;

  /// No description provided for @runEnd.
  ///
  /// In en, this message translates to:
  /// **'At the end of the run'**
  String get runEnd;

  /// No description provided for @allReviews.
  ///
  /// In en, this message translates to:
  /// **'Wait for all reviews'**
  String get allReviews;

  /// No description provided for @minorNote.
  ///
  /// In en, this message translates to:
  /// **'Minor issue'**
  String get minorNote;

  /// No description provided for @concernNote.
  ///
  /// In en, this message translates to:
  /// **'Concern'**
  String get concernNote;

  /// No description provided for @blockerNote.
  ///
  /// In en, this message translates to:
  /// **'Blocker'**
  String get blockerNote;

  /// No description provided for @memberPatterns.
  ///
  /// In en, this message translates to:
  /// **'Model patterns, one per line'**
  String get memberPatterns;

  /// No description provided for @automaticDistillation.
  ///
  /// In en, this message translates to:
  /// **'Automatic memory extraction'**
  String get automaticDistillation;

  /// No description provided for @automaticDistillationHelp.
  ///
  /// In en, this message translates to:
  /// **'While the gateway is running, Crabforge sends user messages from quiet sessions to the selected model route. Review the resulting candidates in the memory library.'**
  String get automaticDistillationHelp;

  /// No description provided for @distillationEnabled.
  ///
  /// In en, this message translates to:
  /// **'Enabled'**
  String get distillationEnabled;

  /// No description provided for @distillationLookback.
  ///
  /// In en, this message translates to:
  /// **'Lookback in days'**
  String get distillationLookback;

  /// No description provided for @allSessions.
  ///
  /// In en, this message translates to:
  /// **'All listed sessions'**
  String get allSessions;

  /// No description provided for @distillationRun.
  ///
  /// In en, this message translates to:
  /// **'Read now'**
  String get distillationRun;

  /// No description provided for @pluginBundles.
  ///
  /// In en, this message translates to:
  /// **'Shared plugin library'**
  String get pluginBundles;

  /// No description provided for @piProjectPackages.
  ///
  /// In en, this message translates to:
  /// **'Pi project packages'**
  String get piProjectPackages;

  /// No description provided for @claudeProjectPackages.
  ///
  /// In en, this message translates to:
  /// **'Claude Code project plugins'**
  String get claudeProjectPackages;

  /// No description provided for @codexProjectPackages.
  ///
  /// In en, this message translates to:
  /// **'Codex project plugins'**
  String get codexProjectPackages;

  /// No description provided for @antigravityProjectPackages.
  ///
  /// In en, this message translates to:
  /// **'Antigravity project plugins'**
  String get antigravityProjectPackages;

  /// No description provided for @workspacePluginConfirm.
  ///
  /// In en, this message translates to:
  /// **'The client can run code from the reviewed plugin when you open this trusted project.'**
  String get workspacePluginConfirm;

  /// No description provided for @claudePackageConfirm.
  ///
  /// In en, this message translates to:
  /// **'Claude Code will install the reviewed plugin for this project. It can run plugin hooks when you open the project.'**
  String get claudePackageConfirm;

  /// No description provided for @piPackageConfirm.
  ///
  /// In en, this message translates to:
  /// **'Pi can run package extensions when you open a trusted project.'**
  String get piPackageConfirm;

  /// No description provided for @piExportAssignments.
  ///
  /// In en, this message translates to:
  /// **'Export assignments'**
  String get piExportAssignments;

  /// No description provided for @piApplyAssignments.
  ///
  /// In en, this message translates to:
  /// **'Apply assignments'**
  String get piApplyAssignments;

  /// No description provided for @piAssignmentsTooLarge.
  ///
  /// In en, this message translates to:
  /// **'The assignment file exceeds 1 MiB.'**
  String get piAssignmentsTooLarge;

  /// No description provided for @piPackageStatus.
  ///
  /// In en, this message translates to:
  /// **'{status, select, available{Available to assign} applied{Assigned} pending{Ready to sync} detached{Bundle removed from library} conflict{Existing entry kept} other{}}'**
  String piPackageStatus(String status);

  /// No description provided for @importPluginBundle.
  ///
  /// In en, this message translates to:
  /// **'Import plugin bundle'**
  String get importPluginBundle;

  /// No description provided for @previewPluginBundle.
  ///
  /// In en, this message translates to:
  /// **'Preview bundle'**
  String get previewPluginBundle;

  /// No description provided for @pluginBundleSource.
  ///
  /// In en, this message translates to:
  /// **'Plugin folder, manifest, or Git URL'**
  String get pluginBundleSource;

  /// No description provided for @noPluginBundles.
  ///
  /// In en, this message translates to:
  /// **'No plugin bundles saved.'**
  String get noPluginBundles;

  /// No description provided for @otherPluginEntries.
  ///
  /// In en, this message translates to:
  /// **'Other manifest entries'**
  String get otherPluginEntries;

  /// No description provided for @noBundleResources.
  ///
  /// In en, this message translates to:
  /// **'No resources in this file.'**
  String get noBundleResources;

  /// No description provided for @copyBundleResource.
  ///
  /// In en, this message translates to:
  /// **'Copy to library'**
  String get copyBundleResource;

  /// No description provided for @bundleResourceCopied.
  ///
  /// In en, this message translates to:
  /// **'Copied to library'**
  String get bundleResourceCopied;

  /// No description provided for @openPluginArchive.
  ///
  /// In en, this message translates to:
  /// **'Open TAR archive'**
  String get openPluginArchive;

  /// No description provided for @exportPluginArchive.
  ///
  /// In en, this message translates to:
  /// **'Export plugin archive'**
  String get exportPluginArchive;

  /// No description provided for @pluginArchiveSaved.
  ///
  /// In en, this message translates to:
  /// **'Plugin archive saved'**
  String get pluginArchiveSaved;

  /// No description provided for @pluginCatalog.
  ///
  /// In en, this message translates to:
  /// **'Browse plugins'**
  String get pluginCatalog;

  /// No description provided for @noAvailablePlugins.
  ///
  /// In en, this message translates to:
  /// **'No plugins available from these marketplaces.'**
  String get noAvailablePlugins;

  /// No description provided for @exportPluginSettings.
  ///
  /// In en, this message translates to:
  /// **'Export plugin settings'**
  String get exportPluginSettings;

  /// No description provided for @importPluginSettings.
  ///
  /// In en, this message translates to:
  /// **'Import plugin settings'**
  String get importPluginSettings;

  /// No description provided for @claudePlugins.
  ///
  /// In en, this message translates to:
  /// **'Claude Code plugins'**
  String get claudePlugins;

  /// No description provided for @pluginMarketplaces.
  ///
  /// In en, this message translates to:
  /// **'Marketplaces'**
  String get pluginMarketplaces;

  /// No description provided for @addPluginMarketplace.
  ///
  /// In en, this message translates to:
  /// **'Add marketplace'**
  String get addPluginMarketplace;

  /// No description provided for @pluginSource.
  ///
  /// In en, this message translates to:
  /// **'Marketplace path or URL'**
  String get pluginSource;

  /// No description provided for @installPlugin.
  ///
  /// In en, this message translates to:
  /// **'Install plugin'**
  String get installPlugin;

  /// No description provided for @nativePluginRegistry.
  ///
  /// In en, this message translates to:
  /// **'Native plugin registry'**
  String get nativePluginRegistry;

  /// No description provided for @nativePluginOpenIndex.
  ///
  /// In en, this message translates to:
  /// **'Open registry file'**
  String get nativePluginOpenIndex;

  /// No description provided for @nativePluginSearch.
  ///
  /// In en, this message translates to:
  /// **'Search plugins'**
  String get nativePluginSearch;

  /// No description provided for @nativePluginNoResults.
  ///
  /// In en, this message translates to:
  /// **'No matching plugins'**
  String get nativePluginNoResults;

  /// No description provided for @nativePluginUnavailable.
  ///
  /// In en, this message translates to:
  /// **'No executable for this platform'**
  String get nativePluginUnavailable;

  /// No description provided for @nativePluginDigest.
  ///
  /// In en, this message translates to:
  /// **'SHA-256 from the publisher’s release'**
  String get nativePluginDigest;

  /// No description provided for @nativePluginRuntime.
  ///
  /// In en, this message translates to:
  /// **'Select the local runtime'**
  String get nativePluginRuntime;

  /// No description provided for @nativePluginTrust.
  ///
  /// In en, this message translates to:
  /// **'This executable will run with your user permissions. Verify the publisher before installing.'**
  String get nativePluginTrust;

  /// No description provided for @updatePlugin.
  ///
  /// In en, this message translates to:
  /// **'Update plugin'**
  String get updatePlugin;

  /// No description provided for @enablePlugin.
  ///
  /// In en, this message translates to:
  /// **'Enable plugin'**
  String get enablePlugin;

  /// No description provided for @disablePlugin.
  ///
  /// In en, this message translates to:
  /// **'Disable plugin'**
  String get disablePlugin;

  /// No description provided for @pluginEnabled.
  ///
  /// In en, this message translates to:
  /// **'Enabled'**
  String get pluginEnabled;

  /// No description provided for @noClaudePlugins.
  ///
  /// In en, this message translates to:
  /// **'No Claude Code plugins installed for this scope.'**
  String get noClaudePlugins;

  /// No description provided for @shareGroup.
  ///
  /// In en, this message translates to:
  /// **'Copy group to share'**
  String get shareGroup;

  /// No description provided for @groupCopied.
  ///
  /// In en, this message translates to:
  /// **'Group copied to clipboard'**
  String get groupCopied;

  /// No description provided for @importGroup.
  ///
  /// In en, this message translates to:
  /// **'Import group'**
  String get importGroup;

  /// No description provided for @sharedGroupText.
  ///
  /// In en, this message translates to:
  /// **'Shared group text'**
  String get sharedGroupText;

  /// No description provided for @replaceGroup.
  ///
  /// In en, this message translates to:
  /// **'Replace an existing group with the same ID'**
  String get replaceGroup;

  /// No description provided for @missingMembers.
  ///
  /// In en, this message translates to:
  /// **'Unavailable members'**
  String get missingMembers;

  /// No description provided for @replacedMembers.
  ///
  /// In en, this message translates to:
  /// **'Member substitutions'**
  String get replacedMembers;

  /// No description provided for @routeSession.
  ///
  /// In en, this message translates to:
  /// **'Session {id}'**
  String routeSession(String id);

  /// No description provided for @enableGroup.
  ///
  /// In en, this message translates to:
  /// **'Enable group'**
  String get enableGroup;

  /// No description provided for @disableGroup.
  ///
  /// In en, this message translates to:
  /// **'Disable group'**
  String get disableGroup;

  /// No description provided for @listGroupModels.
  ///
  /// In en, this message translates to:
  /// **'Show member models in client catalogs'**
  String get listGroupModels;

  /// No description provided for @copyGroup.
  ///
  /// In en, this message translates to:
  /// **'Duplicate group'**
  String get copyGroup;

  /// No description provided for @groupNote.
  ///
  /// In en, this message translates to:
  /// **'Group note (optional)'**
  String get groupNote;

  /// No description provided for @firstContentSeconds.
  ///
  /// In en, this message translates to:
  /// **'First content timeout (seconds)'**
  String get firstContentSeconds;

  /// No description provided for @groupFirstContentHelp.
  ///
  /// In en, this message translates to:
  /// **'Use 0 to inherit or -1 to wait for the member.'**
  String get groupFirstContentHelp;

  /// No description provided for @defaultFirstContentHelp.
  ///
  /// In en, this message translates to:
  /// **'Default for route groups. Use 0 or -1 to wait for each member.'**
  String get defaultFirstContentHelp;

  /// No description provided for @invalidFirstContent.
  ///
  /// In en, this message translates to:
  /// **'Enter a whole number from -1 to 2147483647.'**
  String get invalidFirstContent;

  /// No description provided for @groupPatienceSeconds.
  ///
  /// In en, this message translates to:
  /// **'Retry patience (seconds)'**
  String get groupPatienceSeconds;

  /// No description provided for @groupPatienceHelp.
  ///
  /// In en, this message translates to:
  /// **'Use 0 to inherit, or -1 to disable retries.'**
  String get groupPatienceHelp;

  /// No description provided for @groupRoutingRules.
  ///
  /// In en, this message translates to:
  /// **'Routing rules (JSON)'**
  String get groupRoutingRules;

  /// No description provided for @invalidGroupRoutingRules.
  ///
  /// In en, this message translates to:
  /// **'Enter a JSON array of rules or a JSON object with a rules array.'**
  String get invalidGroupRoutingRules;

  /// No description provided for @classifyTimeoutSeconds.
  ///
  /// In en, this message translates to:
  /// **'Classifier timeout (seconds)'**
  String get classifyTimeoutSeconds;

  /// No description provided for @classifyTimeoutHelp.
  ///
  /// In en, this message translates to:
  /// **'Use 1 to 60 seconds, or 0 for the 15-second default.'**
  String get classifyTimeoutHelp;

  /// No description provided for @defaultGroupPatienceHelp.
  ///
  /// In en, this message translates to:
  /// **'Use 0 for 60 seconds, or -1 to disable retries.'**
  String get defaultGroupPatienceHelp;

  /// No description provided for @invalidGroupPatience.
  ///
  /// In en, this message translates to:
  /// **'Enter a whole number from -1 to 240.'**
  String get invalidGroupPatience;

  /// No description provided for @enableMember.
  ///
  /// In en, this message translates to:
  /// **'Enable member'**
  String get enableMember;

  /// No description provided for @disableMember.
  ///
  /// In en, this message translates to:
  /// **'Disable member'**
  String get disableMember;

  /// No description provided for @manualRouting.
  ///
  /// In en, this message translates to:
  /// **'Manual selection'**
  String get manualRouting;

  /// No description provided for @selectMember.
  ///
  /// In en, this message translates to:
  /// **'Select this member'**
  String get selectMember;

  /// No description provided for @providerCatalogs.
  ///
  /// In en, this message translates to:
  /// **'models.dev catalog IDs (optional)'**
  String get providerCatalogs;

  /// No description provided for @anthropicAuthHeader.
  ///
  /// In en, this message translates to:
  /// **'Anthropic API key header'**
  String get anthropicAuthHeader;

  /// No description provided for @automaticAuthHeader.
  ///
  /// In en, this message translates to:
  /// **'Automatic'**
  String get automaticAuthHeader;

  /// No description provided for @autoGroups.
  ///
  /// In en, this message translates to:
  /// **'Group matching models across providers'**
  String get autoGroups;

  /// No description provided for @restoreGroup.
  ///
  /// In en, this message translates to:
  /// **'Restore group'**
  String get restoreGroup;

  /// No description provided for @vertexProject.
  ///
  /// In en, this message translates to:
  /// **'Vertex AI project settings'**
  String get vertexProject;

  /// No description provided for @cloudProjectId.
  ///
  /// In en, this message translates to:
  /// **'Google Cloud project ID'**
  String get cloudProjectId;

  /// No description provided for @vertexLocation.
  ///
  /// In en, this message translates to:
  /// **'Vertex AI location'**
  String get vertexLocation;

  /// No description provided for @googleCredentials.
  ///
  /// In en, this message translates to:
  /// **'ADC file (optional)'**
  String get googleCredentials;

  /// No description provided for @impersonateAccount.
  ///
  /// In en, this message translates to:
  /// **'Service account to impersonate (optional)'**
  String get impersonateAccount;

  /// No description provided for @models.
  ///
  /// In en, this message translates to:
  /// **'Models'**
  String get models;

  /// No description provided for @modelCopied.
  ///
  /// In en, this message translates to:
  /// **'Model ID copied'**
  String get modelCopied;

  /// No description provided for @noModelsFound.
  ///
  /// In en, this message translates to:
  /// **'No matching models'**
  String get noModelsFound;

  /// No description provided for @routingStrategy.
  ///
  /// In en, this message translates to:
  /// **'Routing strategy'**
  String get routingStrategy;

  /// No description provided for @listedOrder.
  ///
  /// In en, this message translates to:
  /// **'Listed order'**
  String get listedOrder;

  /// No description provided for @weightedOrder.
  ///
  /// In en, this message translates to:
  /// **'Weighted round robin'**
  String get weightedOrder;

  /// No description provided for @memberWeight.
  ///
  /// In en, this message translates to:
  /// **'Member weight'**
  String get memberWeight;

  /// No description provided for @invalidWeight.
  ///
  /// In en, this message translates to:
  /// **'Enter a whole number from 1 to 1000.'**
  String get invalidWeight;

  /// No description provided for @providers.
  ///
  /// In en, this message translates to:
  /// **'Providers'**
  String get providers;

  /// No description provided for @routes.
  ///
  /// In en, this message translates to:
  /// **'Routes'**
  String get routes;

  /// No description provided for @groups.
  ///
  /// In en, this message translates to:
  /// **'Route groups'**
  String get groups;

  /// No description provided for @gateway.
  ///
  /// In en, this message translates to:
  /// **'Gateway'**
  String get gateway;

  /// No description provided for @language.
  ///
  /// In en, this message translates to:
  /// **'Language'**
  String get language;

  /// No description provided for @systemLanguage.
  ///
  /// In en, this message translates to:
  /// **'System language'**
  String get systemLanguage;

  /// No description provided for @confirmRemove.
  ///
  /// In en, this message translates to:
  /// **'Remove {value}?'**
  String confirmRemove(String value);

  /// No description provided for @cancel.
  ///
  /// In en, this message translates to:
  /// **'Cancel'**
  String get cancel;

  /// No description provided for @remove.
  ///
  /// In en, this message translates to:
  /// **'Remove'**
  String get remove;

  /// No description provided for @save.
  ///
  /// In en, this message translates to:
  /// **'Save'**
  String get save;

  /// No description provided for @webLogin.
  ///
  /// In en, this message translates to:
  /// **'Web sign-in'**
  String get webLogin;

  /// No description provided for @antigravityPlugin.
  ///
  /// In en, this message translates to:
  /// **'Antigravity plugin'**
  String get antigravityPlugin;

  /// No description provided for @webSignOut.
  ///
  /// In en, this message translates to:
  /// **'Sign out'**
  String get webSignOut;

  /// No description provided for @webSwitchAccount.
  ///
  /// In en, this message translates to:
  /// **'Switch account'**
  String get webSwitchAccount;

  /// No description provided for @loginHelp.
  ///
  /// In en, this message translates to:
  /// **'Complete sign-in in Chrome, then verify the account here.'**
  String get loginHelp;

  /// No description provided for @doubaoLoginHelp.
  ///
  /// In en, this message translates to:
  /// **'Sign in to Doubao in Chrome, then verify here. The Chrome window will move to the background and keep the session open.'**
  String get doubaoLoginHelp;

  /// No description provided for @doubaoLoginVerified.
  ///
  /// In en, this message translates to:
  /// **'Doubao sign-in verified. The Chrome session is running in the background.'**
  String get doubaoLoginVerified;

  /// No description provided for @closeLogin.
  ///
  /// In en, this message translates to:
  /// **'Verify sign-in'**
  String get closeLogin;

  /// No description provided for @webLoginVerified.
  ///
  /// In en, this message translates to:
  /// **'Web sign-in verified'**
  String get webLoginVerified;

  /// No description provided for @webLoginCatalogWarning.
  ///
  /// In en, this message translates to:
  /// **'Sign-in verified. Model refresh failed: {reason}'**
  String webLoginCatalogWarning(String reason);

  /// No description provided for @chatgptSubscription.
  ///
  /// In en, this message translates to:
  /// **'ChatGPT subscription · Codex'**
  String get chatgptSubscription;

  /// No description provided for @chatgptSubscriptionHelp.
  ///
  /// In en, this message translates to:
  /// **'Connect an eligible ChatGPT account through the official Codex CLI.'**
  String get chatgptSubscriptionHelp;

  /// No description provided for @chatgptConnect.
  ///
  /// In en, this message translates to:
  /// **'Connect ChatGPT'**
  String get chatgptConnect;

  /// No description provided for @chatgptConnected.
  ///
  /// In en, this message translates to:
  /// **'Signed in. Account models are available in Models.'**
  String get chatgptConnected;

  /// No description provided for @chatgptDeviceHelp.
  ///
  /// In en, this message translates to:
  /// **'Open the verification address on a device you trust and enter this one-time code. Crabforge will detect when you finish.'**
  String get chatgptDeviceHelp;

  /// No description provided for @chatgptBrowserHelp.
  ///
  /// In en, this message translates to:
  /// **'Finish signing in on OpenAI’s website. Crabforge will detect when you finish.'**
  String get chatgptBrowserHelp;

  /// No description provided for @chatgptUseDeviceCode.
  ///
  /// In en, this message translates to:
  /// **'Use a device code'**
  String get chatgptUseDeviceCode;

  /// No description provided for @chatgptOpenVerification.
  ///
  /// In en, this message translates to:
  /// **'Open OpenAI sign-in'**
  String get chatgptOpenVerification;

  /// No description provided for @antigravitySubscription.
  ///
  /// In en, this message translates to:
  /// **'Google Antigravity subscription'**
  String get antigravitySubscription;

  /// No description provided for @antigravitySubscriptionHelp.
  ///
  /// In en, this message translates to:
  /// **'Connect a Google account through the official Antigravity CLI (agy 1.5.17 or later).'**
  String get antigravitySubscriptionHelp;

  /// No description provided for @antigravityConnect.
  ///
  /// In en, this message translates to:
  /// **'Sign in with Google'**
  String get antigravityConnect;

  /// No description provided for @antigravityBrowserHelp.
  ///
  /// In en, this message translates to:
  /// **'Finish signing in on Google’s website. Crabforge will detect when you finish.'**
  String get antigravityBrowserHelp;

  /// No description provided for @planConsole.
  ///
  /// In en, this message translates to:
  /// **'Open subscription console'**
  String get planConsole;

  /// No description provided for @chatgptCopyUrl.
  ///
  /// In en, this message translates to:
  /// **'Copy verification address'**
  String get chatgptCopyUrl;

  /// No description provided for @chatgptCopyCode.
  ///
  /// In en, this message translates to:
  /// **'Copy device code'**
  String get chatgptCopyCode;

  /// No description provided for @chatgptDisconnect.
  ///
  /// In en, this message translates to:
  /// **'Sign out'**
  String get chatgptDisconnect;

  /// No description provided for @mcpAddExecutable.
  ///
  /// In en, this message translates to:
  /// **'Add native executable'**
  String get mcpAddExecutable;

  /// No description provided for @duplicateGroup.
  ///
  /// In en, this message translates to:
  /// **'This group ID already exists.'**
  String get duplicateGroup;

  /// No description provided for @addProvider.
  ///
  /// In en, this message translates to:
  /// **'Add provider'**
  String get addProvider;

  /// No description provided for @newGroup.
  ///
  /// In en, this message translates to:
  /// **'New group'**
  String get newGroup;

  /// No description provided for @stopToEdit.
  ///
  /// In en, this message translates to:
  /// **'Stop the gateway to edit its configuration.'**
  String get stopToEdit;

  /// No description provided for @reload.
  ///
  /// In en, this message translates to:
  /// **'Reload'**
  String get reload;

  /// No description provided for @reloadConfig.
  ///
  /// In en, this message translates to:
  /// **'Reload configuration'**
  String get reloadConfig;

  /// No description provided for @providerCount.
  ///
  /// In en, this message translates to:
  /// **'Providers: {count}'**
  String providerCount(int count);

  /// No description provided for @presetCount.
  ///
  /// In en, this message translates to:
  /// **'Choose from {count} API presets or enter a custom base URL.'**
  String presetCount(int count);

  /// No description provided for @providerHelp.
  ///
  /// In en, this message translates to:
  /// **'Add an upstream URL and model ID to enable client requests.'**
  String get providerHelp;

  /// No description provided for @removeProvider.
  ///
  /// In en, this message translates to:
  /// **'Remove provider'**
  String get removeProvider;

  /// No description provided for @webProviders.
  ///
  /// In en, this message translates to:
  /// **'Browser proxy'**
  String get webProviders;

  /// No description provided for @webHelp.
  ///
  /// In en, this message translates to:
  /// **'Install Chrome and a matching ChromeDriver. Add a site and verify sign-in, then copy the browser proxy base URL and key from Gateway.'**
  String get webHelp;

  /// No description provided for @webPendingAuthorization.
  ///
  /// In en, this message translates to:
  /// **'Doubao, Qwen, and Tencent Yuanbao require provider authorization for consumer web integration.'**
  String get webPendingAuthorization;

  /// No description provided for @doubaoBrand.
  ///
  /// In en, this message translates to:
  /// **'Doubao'**
  String get doubaoBrand;

  /// No description provided for @qwenBrand.
  ///
  /// In en, this message translates to:
  /// **'Qwen'**
  String get qwenBrand;

  /// No description provided for @yuanbaoBrand.
  ///
  /// In en, this message translates to:
  /// **'Tencent Yuanbao'**
  String get yuanbaoBrand;

  /// No description provided for @openOfficialWebSite.
  ///
  /// In en, this message translates to:
  /// **'Open {site} website'**
  String openOfficialWebSite(String site);

  /// No description provided for @webApiBase.
  ///
  /// In en, this message translates to:
  /// **'Browser proxy base URL'**
  String get webApiBase;

  /// No description provided for @copyWebApiBase.
  ///
  /// In en, this message translates to:
  /// **'Copy browser proxy base URL'**
  String get copyWebApiBase;

  /// No description provided for @importOfflineModel.
  ///
  /// In en, this message translates to:
  /// **'Import GGUF model'**
  String get importOfflineModel;

  /// No description provided for @localAgent.
  ///
  /// In en, this message translates to:
  /// **'Local agent'**
  String get localAgent;

  /// No description provided for @localAgentSetup.
  ///
  /// In en, this message translates to:
  /// **'Choose any skills or a folder the agent may read in this session.'**
  String get localAgentSetup;

  /// No description provided for @localAgentFolder.
  ///
  /// In en, this message translates to:
  /// **'Choose read-only folder'**
  String get localAgentFolder;

  /// No description provided for @localAgentSkillLabel.
  ///
  /// In en, this message translates to:
  /// **'Skills'**
  String get localAgentSkillLabel;

  /// No description provided for @localAgentBegin.
  ///
  /// In en, this message translates to:
  /// **'Start session'**
  String get localAgentBegin;

  /// No description provided for @localAgentReset.
  ///
  /// In en, this message translates to:
  /// **'New session'**
  String get localAgentReset;

  /// No description provided for @localAgentPrompt.
  ///
  /// In en, this message translates to:
  /// **'Message the local agent'**
  String get localAgentPrompt;

  /// No description provided for @localAgentWebModel.
  ///
  /// In en, this message translates to:
  /// **'Web consultation model'**
  String get localAgentWebModel;

  /// No description provided for @localAgentWebPrimaryHelp.
  ///
  /// In en, this message translates to:
  /// **'This website can receive the conversation and results from the files and skills you allow below.'**
  String get localAgentWebPrimaryHelp;

  /// No description provided for @localAgentWebOff.
  ///
  /// In en, this message translates to:
  /// **'Off'**
  String get localAgentWebOff;

  /// No description provided for @localAgentWebHelp.
  ///
  /// In en, this message translates to:
  /// **'Start a message with /web to send only that question to the selected website.'**
  String get localAgentWebHelp;

  /// No description provided for @localAgentWebHint.
  ///
  /// In en, this message translates to:
  /// **'/web your question'**
  String get localAgentWebHint;

  /// No description provided for @localAgentSend.
  ///
  /// In en, this message translates to:
  /// **'Send'**
  String get localAgentSend;

  /// No description provided for @localAgentStop.
  ///
  /// In en, this message translates to:
  /// **'Stop response'**
  String get localAgentStop;

  /// No description provided for @localAgentOutputLimit.
  ///
  /// In en, this message translates to:
  /// **'The model reached its output limit.'**
  String get localAgentOutputLimit;

  /// No description provided for @localAgentYou.
  ///
  /// In en, this message translates to:
  /// **'You'**
  String get localAgentYou;

  /// No description provided for @localAgentClose.
  ///
  /// In en, this message translates to:
  /// **'Close session'**
  String get localAgentClose;

  /// No description provided for @offlineModelId.
  ///
  /// In en, this message translates to:
  /// **'Model ID'**
  String get offlineModelId;

  /// No description provided for @webSite.
  ///
  /// In en, this message translates to:
  /// **'{value} Web'**
  String webSite(String value);

  /// No description provided for @groupNeedsProvider.
  ///
  /// In en, this message translates to:
  /// **'Add a provider and model before creating a route group.'**
  String get groupNeedsProvider;

  /// No description provided for @groupHelp.
  ///
  /// In en, this message translates to:
  /// **'Add members in priority order. On rate limits or server errors, the gateway tries the next member.'**
  String get groupHelp;

  /// No description provided for @removeGroup.
  ///
  /// In en, this message translates to:
  /// **'Remove group'**
  String get removeGroup;

  /// No description provided for @recentAttempts.
  ///
  /// In en, this message translates to:
  /// **'Recent upstream attempts: {count}'**
  String recentAttempts(int count);

  /// No description provided for @historyLimit.
  ///
  /// In en, this message translates to:
  /// **'Current gateway process · 128 most recent attempts'**
  String get historyLimit;

  /// No description provided for @routeAwaiting.
  ///
  /// In en, this message translates to:
  /// **'Awaiting upstream'**
  String get routeAwaiting;

  /// No description provided for @routeCancelled.
  ///
  /// In en, this message translates to:
  /// **'Cancelled before response'**
  String get routeCancelled;

  /// No description provided for @routeUnknownClient.
  ///
  /// In en, this message translates to:
  /// **'Unknown client'**
  String get routeUnknownClient;

  /// No description provided for @routeElapsed.
  ///
  /// In en, this message translates to:
  /// **'{milliseconds} ms'**
  String routeElapsed(int milliseconds);

  /// No description provided for @waiting.
  ///
  /// In en, this message translates to:
  /// **'Waiting for a client request.'**
  String get waiting;

  /// No description provided for @historyHelp.
  ///
  /// In en, this message translates to:
  /// **'Start the gateway to see route history.'**
  String get historyHelp;

  /// No description provided for @running.
  ///
  /// In en, this message translates to:
  /// **'Gateway running'**
  String get running;

  /// No description provided for @stopped.
  ///
  /// In en, this message translates to:
  /// **'Gateway stopped'**
  String get stopped;

  /// No description provided for @stop.
  ///
  /// In en, this message translates to:
  /// **'Stop gateway'**
  String get stop;

  /// No description provided for @start.
  ///
  /// In en, this message translates to:
  /// **'Start gateway'**
  String get start;

  /// No description provided for @keyCopied.
  ///
  /// In en, this message translates to:
  /// **'Gateway key copied'**
  String get keyCopied;

  /// No description provided for @copyKey.
  ///
  /// In en, this message translates to:
  /// **'Copy client key'**
  String get copyKey;

  /// No description provided for @networkSettings.
  ///
  /// In en, this message translates to:
  /// **'Network settings'**
  String get networkSettings;

  /// No description provided for @browserOrigins.
  ///
  /// In en, this message translates to:
  /// **'Allowed browser origins (one per line)'**
  String get browserOrigins;

  /// No description provided for @localPeer.
  ///
  /// In en, this message translates to:
  /// **'Local peer ID'**
  String get localPeer;

  /// No description provided for @copyPeer.
  ///
  /// In en, this message translates to:
  /// **'Copy peer ID'**
  String get copyPeer;

  /// No description provided for @peerCopied.
  ///
  /// In en, this message translates to:
  /// **'Peer ID copied'**
  String get peerCopied;

  /// No description provided for @listenAddress.
  ///
  /// In en, this message translates to:
  /// **'Listen address'**
  String get listenAddress;

  /// No description provided for @disabled.
  ///
  /// In en, this message translates to:
  /// **'Disabled'**
  String get disabled;

  /// No description provided for @trustedPeers.
  ///
  /// In en, this message translates to:
  /// **'Trusted peers'**
  String get trustedPeers;

  /// No description provided for @clients.
  ///
  /// In en, this message translates to:
  /// **'Client connections'**
  String get clients;

  /// No description provided for @clientPicker.
  ///
  /// In en, this message translates to:
  /// **'Client'**
  String get clientPicker;

  /// No description provided for @clientAddressPending.
  ///
  /// In en, this message translates to:
  /// **'Start the gateway to get this client’s address.'**
  String get clientAddressPending;

  /// No description provided for @clientSettings.
  ///
  /// In en, this message translates to:
  /// **'Client settings'**
  String get clientSettings;

  /// No description provided for @clientResources.
  ///
  /// In en, this message translates to:
  /// **'Local resources'**
  String get clientResources;

  /// No description provided for @supportedClients.
  ///
  /// In en, this message translates to:
  /// **'Client profiles'**
  String get supportedClients;

  /// No description provided for @noProviderModels.
  ///
  /// In en, this message translates to:
  /// **'No models configured'**
  String get noProviderModels;

  /// No description provided for @noMatchingAttempts.
  ///
  /// In en, this message translates to:
  /// **'No requests match your search.'**
  String get noMatchingAttempts;

  /// No description provided for @agentRoot.
  ///
  /// In en, this message translates to:
  /// **'Client API root URL'**
  String get agentRoot;

  /// No description provided for @copyRoot.
  ///
  /// In en, this message translates to:
  /// **'Copy root URL'**
  String get copyRoot;

  /// No description provided for @rootCopied.
  ///
  /// In en, this message translates to:
  /// **'Root URL copied'**
  String get rootCopied;

  /// No description provided for @agentHelp.
  ///
  /// In en, this message translates to:
  /// **'For Chat Completions and Responses, add /v1 to this URL.'**
  String get agentHelp;

  /// No description provided for @tunnel.
  ///
  /// In en, this message translates to:
  /// **'Remote gateway tunnel'**
  String get tunnel;

  /// No description provided for @disconnected.
  ///
  /// In en, this message translates to:
  /// **'Disconnected'**
  String get disconnected;

  /// No description provided for @connect.
  ///
  /// In en, this message translates to:
  /// **'Connect'**
  String get connect;

  /// No description provided for @disconnect.
  ///
  /// In en, this message translates to:
  /// **'Disconnect'**
  String get disconnect;

  /// No description provided for @apiBase.
  ///
  /// In en, this message translates to:
  /// **'API base URL'**
  String get apiBase;

  /// No description provided for @copyBase.
  ///
  /// In en, this message translates to:
  /// **'Copy base URL'**
  String get copyBase;

  /// No description provided for @baseCopied.
  ///
  /// In en, this message translates to:
  /// **'API base URL copied'**
  String get baseCopied;

  /// No description provided for @changed.
  ///
  /// In en, this message translates to:
  /// **'Provider settings changed. Fetch models again.'**
  String get changed;

  /// No description provided for @catalogRefreshInterval.
  ///
  /// In en, this message translates to:
  /// **'Model directory refresh interval'**
  String get catalogRefreshInterval;

  /// No description provided for @catalogAutoInclude.
  ///
  /// In en, this message translates to:
  /// **'Automatically include models matching these rules'**
  String get catalogAutoInclude;

  /// No description provided for @modelsRead.
  ///
  /// In en, this message translates to:
  /// **'Models found: {count}. Edit the list before saving.'**
  String modelsRead(int count);

  /// No description provided for @presetLoaded.
  ///
  /// In en, this message translates to:
  /// **'Preset models loaded. Adjust the list for your account.'**
  String get presetLoaded;

  /// No description provided for @editProvider.
  ///
  /// In en, this message translates to:
  /// **'Edit provider'**
  String get editProvider;

  /// No description provided for @searchPresets.
  ///
  /// In en, this message translates to:
  /// **'Search presets by name'**
  String get searchPresets;

  /// No description provided for @providerId.
  ///
  /// In en, this message translates to:
  /// **'Provider ID'**
  String get providerId;

  /// No description provided for @renameProvider.
  ///
  /// In en, this message translates to:
  /// **'Rename provider'**
  String get renameProvider;

  /// No description provided for @keyEnv.
  ///
  /// In en, this message translates to:
  /// **'API key environment variable'**
  String get keyEnv;

  /// No description provided for @keyHint.
  ///
  /// In en, this message translates to:
  /// **'Optional for local services or Bedrock with AWS IAM'**
  String get keyHint;

  /// No description provided for @resourceRoot.
  ///
  /// In en, this message translates to:
  /// **'Resource root URL'**
  String get resourceRoot;

  /// No description provided for @modelIds.
  ///
  /// In en, this message translates to:
  /// **'Upstream model IDs, one per line'**
  String get modelIds;

  /// No description provided for @providerFallback.
  ///
  /// In en, this message translates to:
  /// **'Fallback models or groups, in order, one per line'**
  String get providerFallback;

  /// No description provided for @allowProviderFallback.
  ///
  /// In en, this message translates to:
  /// **'Accept fallback requests from other providers'**
  String get allowProviderFallback;

  /// No description provided for @protocolBase.
  ///
  /// In en, this message translates to:
  /// **'{value} base URL'**
  String protocolBase(String value);

  /// No description provided for @catalogUrl.
  ///
  /// In en, this message translates to:
  /// **'Model catalog URL (optional)'**
  String get catalogUrl;

  /// No description provided for @catalogHint.
  ///
  /// In en, this message translates to:
  /// **'Leave blank for the provider’s default catalog'**
  String get catalogHint;

  /// No description provided for @readingModels.
  ///
  /// In en, this message translates to:
  /// **'Loading models'**
  String get readingModels;

  /// No description provided for @readModels.
  ///
  /// In en, this message translates to:
  /// **'Load model catalog'**
  String get readModels;

  /// No description provided for @requiredField.
  ///
  /// In en, this message translates to:
  /// **'This field is required.'**
  String get requiredField;

  /// No description provided for @createGroup.
  ///
  /// In en, this message translates to:
  /// **'Create route group'**
  String get createGroup;

  /// No description provided for @editGroup.
  ///
  /// In en, this message translates to:
  /// **'Edit route group'**
  String get editGroup;

  /// No description provided for @groupId.
  ///
  /// In en, this message translates to:
  /// **'Route group ID'**
  String get groupId;

  /// No description provided for @raisePriority.
  ///
  /// In en, this message translates to:
  /// **'Increase priority'**
  String get raisePriority;

  /// No description provided for @removeMember.
  ///
  /// In en, this message translates to:
  /// **'Remove member'**
  String get removeMember;

  /// No description provided for @addCandidate.
  ///
  /// In en, this message translates to:
  /// **'Add candidate model'**
  String get addCandidate;

  /// No description provided for @connectRemote.
  ///
  /// In en, this message translates to:
  /// **'Connect to remote gateway'**
  String get connectRemote;

  /// No description provided for @remoteQuic.
  ///
  /// In en, this message translates to:
  /// **'Remote QUIC address (include /p2p/PeerID)'**
  String get remoteQuic;

  /// No description provided for @localTunnel.
  ///
  /// In en, this message translates to:
  /// **'Local tunnel listen address'**
  String get localTunnel;

  /// No description provided for @tunnelHelp.
  ///
  /// In en, this message translates to:
  /// **'Trust this peer ID on the remote gateway. Clients connecting to the local tunnel use the remote gateway key.'**
  String get tunnelHelp;

  /// No description provided for @loopback.
  ///
  /// In en, this message translates to:
  /// **'HTTP loopback address'**
  String get loopback;

  /// No description provided for @peerListen.
  ///
  /// In en, this message translates to:
  /// **'P2P listen address (blank to disable)'**
  String get peerListen;

  /// No description provided for @allowedPeers.
  ///
  /// In en, this message translates to:
  /// **'Allowed peer IDs, one per line'**
  String get allowedPeers;

  /// No description provided for @rotateMembers.
  ///
  /// In en, this message translates to:
  /// **'Rotate the first member'**
  String get rotateMembers;
}

class _AppLocalizationsDelegate
    extends LocalizationsDelegate<AppLocalizations> {
  const _AppLocalizationsDelegate();

  @override
  Future<AppLocalizations> load(Locale locale) {
    return SynchronousFuture<AppLocalizations>(lookupAppLocalizations(locale));
  }

  @override
  bool isSupported(Locale locale) => <String>[
    'de',
    'en',
    'es',
    'fr',
    'hi',
    'ja',
    'ko',
    'pt',
    'zh',
  ].contains(locale.languageCode);

  @override
  bool shouldReload(_AppLocalizationsDelegate old) => false;
}

AppLocalizations lookupAppLocalizations(Locale locale) {
  // Lookup logic when only language code is specified.
  switch (locale.languageCode) {
    case 'de':
      return AppLocalizationsDe();
    case 'en':
      return AppLocalizationsEn();
    case 'es':
      return AppLocalizationsEs();
    case 'fr':
      return AppLocalizationsFr();
    case 'hi':
      return AppLocalizationsHi();
    case 'ja':
      return AppLocalizationsJa();
    case 'ko':
      return AppLocalizationsKo();
    case 'pt':
      return AppLocalizationsPt();
    case 'zh':
      return AppLocalizationsZh();
  }

  throw FlutterError(
    'AppLocalizations.delegate failed to load unsupported locale "$locale". This is likely '
    'an issue with the localizations generation tool. Please file an issue '
    'on GitHub with a reproducible sample app and the gen-l10n configuration '
    'that was used.',
  );
}
