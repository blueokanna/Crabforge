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

  /// No description provided for @agyManualSignIn.
  ///
  /// In en, this message translates to:
  /// **'Sign in with an authorization code'**
  String get agyManualSignIn;

  /// No description provided for @agyAuthorizationHelp.
  ///
  /// In en, this message translates to:
  /// **'If the CLI cannot open a browser, open the Google URL it prints and enter the authorization code in the CLI. Google determines which accounts and regions can sign in.'**
  String get agyAuthorizationHelp;

  /// No description provided for @agySignInRequired.
  ///
  /// In en, this message translates to:
  /// **'Open Antigravity CLI and sign in, then refresh usage here.'**
  String get agySignInRequired;

  /// No description provided for @agyLaunchFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not open Antigravity CLI. Check your terminal and Antigravity settings.'**
  String get agyLaunchFailed;

  /// No description provided for @agySharedGateway.
  ///
  /// In en, this message translates to:
  /// **'Antigravity CLI uses the desktop gateway. To use your Google account, turn off that gateway or contact your administrator. You can still launch a Crabforge model directly.'**
  String get agySharedGateway;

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
  /// **'Sync memories'**
  String get memorySync;

  /// No description provided for @backupBucket.
  ///
  /// In en, this message translates to:
  /// **'S3 bucket and folder'**
  String get backupBucket;

  /// No description provided for @backupAzureContainer.
  ///
  /// In en, this message translates to:
  /// **'Azure account, container and folder'**
  String get backupAzureContainer;

  /// No description provided for @backupAzureEndpoint.
  ///
  /// In en, this message translates to:
  /// **'Blob endpoint URL (optional)'**
  String get backupAzureEndpoint;

  /// No description provided for @backupAzureCredential.
  ///
  /// In en, this message translates to:
  /// **'Container SAS URL, SAS token or account key'**
  String get backupAzureCredential;

  /// No description provided for @backupEndpoint.
  ///
  /// In en, this message translates to:
  /// **'Endpoint URL (optional for AWS)'**
  String get backupEndpoint;

  /// No description provided for @backupRegion.
  ///
  /// In en, this message translates to:
  /// **'Signing region (optional)'**
  String get backupRegion;

  /// No description provided for @backupPathStyle.
  ///
  /// In en, this message translates to:
  /// **'Use the bucket name in the URL path'**
  String get backupPathStyle;

  /// No description provided for @backupAccessKey.
  ///
  /// In en, this message translates to:
  /// **'Access key ID'**
  String get backupAccessKey;

  /// No description provided for @backupSecretKey.
  ///
  /// In en, this message translates to:
  /// **'Secret access key'**
  String get backupSecretKey;

  /// No description provided for @backupRepository.
  ///
  /// In en, this message translates to:
  /// **'Private GitHub repository and folder'**
  String get backupRepository;

  /// No description provided for @backupBranch.
  ///
  /// In en, this message translates to:
  /// **'Branch (optional)'**
  String get backupBranch;

  /// No description provided for @backupToken.
  ///
  /// In en, this message translates to:
  /// **'Repository token with Contents read and write access'**
  String get backupToken;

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

  /// No description provided for @syncSaved.
  ///
  /// In en, this message translates to:
  /// **'Saved destination'**
  String get syncSaved;

  /// No description provided for @syncSave.
  ///
  /// In en, this message translates to:
  /// **'Save this destination'**
  String get syncSave;

  /// No description provided for @syncReplace.
  ///
  /// In en, this message translates to:
  /// **'Replace the saved destination'**
  String get syncReplace;

  /// No description provided for @syncSaveHelp.
  ///
  /// In en, this message translates to:
  /// **'Apply sync to save credentials on this device. Scheduled sync runs while the gateway is active.'**
  String get syncSaveHelp;

  /// No description provided for @syncInterval.
  ///
  /// In en, this message translates to:
  /// **'Sync interval'**
  String get syncInterval;

  /// No description provided for @syncManual.
  ///
  /// In en, this message translates to:
  /// **'Manual only'**
  String get syncManual;

  /// No description provided for @syncNow.
  ///
  /// In en, this message translates to:
  /// **'Sync now'**
  String get syncNow;

  /// No description provided for @syncForget.
  ///
  /// In en, this message translates to:
  /// **'Forget destination'**
  String get syncForget;

  /// No description provided for @syncFailed.
  ///
  /// In en, this message translates to:
  /// **'The last sync failed.'**
  String get syncFailed;

  /// No description provided for @syncLast.
  ///
  /// In en, this message translates to:
  /// **'Last successful sync'**
  String get syncLast;

  /// No description provided for @syncNext.
  ///
  /// In en, this message translates to:
  /// **'Next attempt'**
  String get syncNext;

  /// No description provided for @syncRetryAfter.
  ///
  /// In en, this message translates to:
  /// **'Retry available at'**
  String get syncRetryAfter;

  /// No description provided for @syncUnavailable.
  ///
  /// In en, this message translates to:
  /// **'The saved credentials couldn’t be opened. You can still sync once or forget this destination and save it again.'**
  String get syncUnavailable;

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

  /// No description provided for @syncHooks.
  ///
  /// In en, this message translates to:
  /// **'Sync hook definitions'**
  String get syncHooks;

  /// No description provided for @syncHooksHelp.
  ///
  /// In en, this message translates to:
  /// **'Sync commands, events, matchers and timeouts. Client and project assignments stay on this device. Review each downloaded command before assigning it.'**
  String get syncHooksHelp;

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

  /// No description provided for @syncEnvironment.
  ///
  /// In en, this message translates to:
  /// **'Sync variable names'**
  String get syncEnvironment;

  /// No description provided for @syncEnvironmentHelp.
  ///
  /// In en, this message translates to:
  /// **'Only names are shared. Values and client assignments stay on this device. Enter a value locally before assigning a downloaded name.'**
  String get syncEnvironmentHelp;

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

  /// No description provided for @skillGroups.
  ///
  /// In en, this message translates to:
  /// **'Skill groups'**
  String get skillGroups;

  /// No description provided for @editSkillGroup.
  ///
  /// In en, this message translates to:
  /// **'Edit skill group'**
  String get editSkillGroup;

  /// No description provided for @skillGroupHelp.
  ///
  /// In en, this message translates to:
  /// **'Selecting a skill moves it from its previous group. Client assignments stay the same.'**
  String get skillGroupHelp;

  /// No description provided for @ungroupSkills.
  ///
  /// In en, this message translates to:
  /// **'Dissolve group'**
  String get ungroupSkills;

  /// No description provided for @ungroupedSkills.
  ///
  /// In en, this message translates to:
  /// **'Ungrouped'**
  String get ungroupedSkills;

  /// No description provided for @noMatchingSkills.
  ///
  /// In en, this message translates to:
  /// **'No matching skills'**
  String get noMatchingSkills;

  /// No description provided for @skillGroupsSkipped.
  ///
  /// In en, this message translates to:
  /// **'Group changes were skipped. Check that all members are available and review any new or incompatible groups.'**
  String get skillGroupsSkipped;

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

  /// No description provided for @mcpOAuthClient.
  ///
  /// In en, this message translates to:
  /// **'Public OAuth client ID (optional)'**
  String get mcpOAuthClient;

  /// No description provided for @mcpAccountLabel.
  ///
  /// In en, this message translates to:
  /// **'Account name'**
  String get mcpAccountLabel;

  /// No description provided for @mcpAddAccount.
  ///
  /// In en, this message translates to:
  /// **'Add account'**
  String get mcpAddAccount;

  /// No description provided for @mcpExpired.
  ///
  /// In en, this message translates to:
  /// **'Sign in again to renew access'**
  String get mcpExpired;

  /// No description provided for @mcpOAuthHelp.
  ///
  /// In en, this message translates to:
  /// **'Sign in through your browser. Only the gateway owner on this device can use this server while signed in. Leave the ID blank for automatic registration.'**
  String get mcpOAuthHelp;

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

  /// No description provided for @syncMcpDefinitions.
  ///
  /// In en, this message translates to:
  /// **'Sync server definitions'**
  String get syncMcpDefinitions;

  /// No description provided for @syncCommands.
  ///
  /// In en, this message translates to:
  /// **'Sync slash commands'**
  String get syncCommands;

  /// No description provided for @syncSubagents.
  ///
  /// In en, this message translates to:
  /// **'Sync subagents'**
  String get syncSubagents;

  /// No description provided for @syncResourcesHelp.
  ///
  /// In en, this message translates to:
  /// **'Sync definitions in your user library. Downloads start unassigned. Review the prompts before assigning them to a client or project. The preview shows prompt size and a short fingerprint.'**
  String get syncResourcesHelp;

  /// No description provided for @syncResourcesSkipped.
  ///
  /// In en, this message translates to:
  /// **'Skipped definitions that are in use, sensitive, incompatible or awaiting review'**
  String get syncResourcesSkipped;

  /// No description provided for @syncMcpDefinitionsHelp.
  ///
  /// In en, this message translates to:
  /// **'Review server definitions in the encrypted backup. Downloads start disabled. Sign-ins and project assignments stay on this device. Use environment references for credentials.'**
  String get syncMcpDefinitionsHelp;

  /// No description provided for @syncMcpDefinitionsSkipped.
  ///
  /// In en, this message translates to:
  /// **'Servers skipped to preserve local settings or credentials'**
  String get syncMcpDefinitionsSkipped;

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

  /// No description provided for @mcpShared.
  ///
  /// In en, this message translates to:
  /// **'Use the MCP router when enabled'**
  String get mcpShared;

  /// No description provided for @mcpOnDemand.
  ///
  /// In en, this message translates to:
  /// **'Load tools on demand above 10 tools for clients without tool search'**
  String get mcpOnDemand;

  /// No description provided for @mcpSessionAgents.
  ///
  /// In en, this message translates to:
  /// **'Allow local MCP clients to search and read conversations and tool output from these agents'**
  String get mcpSessionAgents;

  /// No description provided for @mcpKeepAlive.
  ///
  /// In en, this message translates to:
  /// **'Keep the server running when idle'**
  String get mcpKeepAlive;

  /// No description provided for @mcpIdle.
  ///
  /// In en, this message translates to:
  /// **'Idle timeout in seconds'**
  String get mcpIdle;

  /// No description provided for @mcpDisabledTools.
  ///
  /// In en, this message translates to:
  /// **'Disabled tools, separated by commas'**
  String get mcpDisabledTools;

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

  /// No description provided for @syncRuleDefinitions.
  ///
  /// In en, this message translates to:
  /// **'Sync rules'**
  String get syncRuleDefinitions;

  /// No description provided for @syncSkills.
  ///
  /// In en, this message translates to:
  /// **'Sync skills'**
  String get syncSkills;

  /// No description provided for @syncPlugins.
  ///
  /// In en, this message translates to:
  /// **'Sync plugin bundles'**
  String get syncPlugins;

  /// No description provided for @syncPluginsHelp.
  ///
  /// In en, this message translates to:
  /// **'Merge complete plugin folders in the encrypted backup. Review downloaded files before assigning them to a project. Sources, installations and project assignments stay on this device.'**
  String get syncPluginsHelp;

  /// No description provided for @syncSkillsHelp.
  ///
  /// In en, this message translates to:
  /// **'Sync groups, SKILL.md and supporting files, including scripts. Source paths and client assignments stay on this device. Review downloaded files before assigning a skill.'**
  String get syncSkillsHelp;

  /// No description provided for @syncRuleDefinitionsHelp.
  ///
  /// In en, this message translates to:
  /// **'Sync Markdown and file patterns. Downloaded rules are unassigned. Review the text and file scope before choosing clients. Rules without patterns apply to every conversation.'**
  String get syncRuleDefinitionsHelp;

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

  /// No description provided for @instructionSets.
  ///
  /// In en, this message translates to:
  /// **'Instruction sets'**
  String get instructionSets;

  /// No description provided for @linkInstructions.
  ///
  /// In en, this message translates to:
  /// **'Link a Markdown file'**
  String get linkInstructions;

  /// No description provided for @linkedInstructionsHelp.
  ///
  /// In en, this message translates to:
  /// **'Use the current file contents at publication. Linked sets stay on this device. Edit the original file to change the text.'**
  String get linkedInstructionsHelp;

  /// No description provided for @followInstructions.
  ///
  /// In en, this message translates to:
  /// **'Update this client when linked files change'**
  String get followInstructions;

  /// No description provided for @stopFollowingInstructions.
  ///
  /// In en, this message translates to:
  /// **'Stop automatic file updates'**
  String get stopFollowingInstructions;

  /// No description provided for @instructionSetIdHelp.
  ///
  /// In en, this message translates to:
  /// **'Use a unique ID of up to 128 characters. Start with A–Z, a–z or 0–9. You can also use dots, hyphens and underscores.'**
  String get instructionSetIdHelp;

  /// No description provided for @addInstructionSet.
  ///
  /// In en, this message translates to:
  /// **'New instruction set'**
  String get addInstructionSet;

  /// No description provided for @editInstructionSet.
  ///
  /// In en, this message translates to:
  /// **'Edit instruction set'**
  String get editInstructionSet;

  /// No description provided for @instructionSetHelp.
  ///
  /// In en, this message translates to:
  /// **'Enabled sets are combined in order for the selected clients. Preview the result before replacing the managed instructions for this client.'**
  String get instructionSetHelp;

  /// No description provided for @instructionExtra.
  ///
  /// In en, this message translates to:
  /// **'Client additions'**
  String get instructionExtra;

  /// No description provided for @publishInstructions.
  ///
  /// In en, this message translates to:
  /// **'Publish instructions'**
  String get publishInstructions;

  /// No description provided for @noInstructions.
  ///
  /// In en, this message translates to:
  /// **'No instructions selected for this client'**
  String get noInstructions;

  /// No description provided for @syncInstructions.
  ///
  /// In en, this message translates to:
  /// **'Sync instruction sets'**
  String get syncInstructions;

  /// No description provided for @syncInstructionsHelp.
  ///
  /// In en, this message translates to:
  /// **'Sync names and Markdown. Downloaded sets start disabled. Assignments, client additions and publication stay on this device.'**
  String get syncInstructionsHelp;

  /// No description provided for @moveEarlier.
  ///
  /// In en, this message translates to:
  /// **'Move up'**
  String get moveEarlier;

  /// No description provided for @moveLater.
  ///
  /// In en, this message translates to:
  /// **'Move down'**
  String get moveLater;

  /// No description provided for @antigravitySharedInstructions.
  ///
  /// In en, this message translates to:
  /// **'Antigravity and agy share this file. Publishing memory here makes global and agy notes available to both clients.'**
  String get antigravitySharedInstructions;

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

  /// No description provided for @mcpVision.
  ///
  /// In en, this message translates to:
  /// **'MCP image recognition'**
  String get mcpVision;

  /// No description provided for @mcpGeneration.
  ///
  /// In en, this message translates to:
  /// **'MCP image and video generation'**
  String get mcpGeneration;

  /// No description provided for @mcpImageModel.
  ///
  /// In en, this message translates to:
  /// **'Image generation model'**
  String get mcpImageModel;

  /// No description provided for @mcpVideo.
  ///
  /// In en, this message translates to:
  /// **'Allow video generation'**
  String get mcpVideo;

  /// No description provided for @mcpVideoModel.
  ///
  /// In en, this message translates to:
  /// **'Video generation model'**
  String get mcpVideoModel;

  /// No description provided for @mcpWebSearch.
  ///
  /// In en, this message translates to:
  /// **'Web search and page reading'**
  String get mcpWebSearch;

  /// No description provided for @mcpWebSearchHelp.
  ///
  /// In en, this message translates to:
  /// **'Codex can search with the MCP router off. Enable the router to expose both tools over MCP.'**
  String get mcpWebSearchHelp;

  /// No description provided for @mcpSearchCount.
  ///
  /// In en, this message translates to:
  /// **'Default search results'**
  String get mcpSearchCount;

  /// No description provided for @mcpMergeSearch.
  ///
  /// In en, this message translates to:
  /// **'Merge results with…'**
  String get mcpMergeSearch;

  /// No description provided for @mcpFallbackSearch.
  ///
  /// In en, this message translates to:
  /// **'Add fallback…'**
  String get mcpFallbackSearch;

  /// No description provided for @searchFallbackHelp.
  ///
  /// In en, this message translates to:
  /// **'Fallbacks run in order. If the primary hits a quota, credit or rate limit and all fallbacks fail, the gateway can try up to two other authorized providers.'**
  String get searchFallbackHelp;

  /// No description provided for @searchApiPlan.
  ///
  /// In en, this message translates to:
  /// **'Additional search APIs'**
  String get searchApiPlan;

  /// No description provided for @searchApiFirst.
  ///
  /// In en, this message translates to:
  /// **'Try search APIs first'**
  String get searchApiFirst;

  /// No description provided for @managedSearch.
  ///
  /// In en, this message translates to:
  /// **'Use gateway search in conversations'**
  String get managedSearch;

  /// No description provided for @managedSearchHelp.
  ///
  /// In en, this message translates to:
  /// **'Use this plan for live web searches in chats and Codex. Pinned accounts and cached or indexed searches keep their original route.'**
  String get managedSearchHelp;

  /// No description provided for @codexWebRunKeep.
  ///
  /// In en, this message translates to:
  /// **'Keep profile setting'**
  String get codexWebRunKeep;

  /// No description provided for @codexWebRunLive.
  ///
  /// In en, this message translates to:
  /// **'Live search'**
  String get codexWebRunLive;

  /// No description provided for @codexWebRunCached.
  ///
  /// In en, this message translates to:
  /// **'Cached only'**
  String get codexWebRunCached;

  /// No description provided for @codexWebRunHelp.
  ///
  /// In en, this message translates to:
  /// **'New profiles start with search disabled. Live search uses the gateway. Cached search requires a compatible relay.'**
  String get codexWebRunHelp;

  /// No description provided for @searchApiOrderHelp.
  ///
  /// In en, this message translates to:
  /// **'If the first option fails, the gateway sends the query to the other. A completed search with no matches ends the query.'**
  String get searchApiOrderHelp;

  /// No description provided for @mcpOptionalKey.
  ///
  /// In en, this message translates to:
  /// **'optional'**
  String get mcpOptionalKey;

  /// No description provided for @mcpKeySelection.
  ///
  /// In en, this message translates to:
  /// **'API key selection'**
  String get mcpKeySelection;

  /// No description provided for @mcpRotateKeys.
  ///
  /// In en, this message translates to:
  /// **'Rotate keys'**
  String get mcpRotateKeys;

  /// No description provided for @mcpOrderedKeys.
  ///
  /// In en, this message translates to:
  /// **'Use keys in order'**
  String get mcpOrderedKeys;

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

  /// No description provided for @distillationStarted.
  ///
  /// In en, this message translates to:
  /// **'Last run started {date} at {time}'**
  String distillationStarted(String date, String time);

  /// No description provided for @distillationSummary.
  ///
  /// In en, this message translates to:
  /// **'Attempts {attempted} · Sessions read {read} · New candidates {proposed}'**
  String distillationSummary(String attempted, String read, String proposed);

  /// No description provided for @reviewMemoryCandidates.
  ///
  /// In en, this message translates to:
  /// **'Review candidate memories'**
  String get reviewMemoryCandidates;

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

  /// No description provided for @pluginLocalProfile.
  ///
  /// In en, this message translates to:
  /// **'Allow the plugin to use my existing CLI sign-in'**
  String get pluginLocalProfile;

  /// No description provided for @pluginVerifiedBundle.
  ///
  /// In en, this message translates to:
  /// **'I verified the release package. Use the bundled SHA-256.'**
  String get pluginVerifiedBundle;

  /// No description provided for @pluginStandardBilling.
  ///
  /// In en, this message translates to:
  /// **'Standard Z.ai or BigModel API usage is billed separately. Do not use a Coding Plan key.'**
  String get pluginStandardBilling;

  /// No description provided for @pluginFreeModels.
  ///
  /// In en, this message translates to:
  /// **'OpenCode CLI · zero-price Zen chat models only'**
  String get pluginFreeModels;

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

  /// No description provided for @deepseekNativeFetch.
  ///
  /// In en, this message translates to:
  /// **'Let DeepSeek Flash open pages during web searches'**
  String get deepseekNativeFetch;

  /// No description provided for @providerSearches.
  ///
  /// In en, this message translates to:
  /// **'This provider runs web searches on Messages or Responses'**
  String get providerSearches;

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

  /// No description provided for @quotaSoonest.
  ///
  /// In en, this message translates to:
  /// **'Earliest quota reset'**
  String get quotaSoonest;

  /// No description provided for @quotaLeastUsed.
  ///
  /// In en, this message translates to:
  /// **'Least used first'**
  String get quotaLeastUsed;

  /// No description provided for @quotaPace.
  ///
  /// In en, this message translates to:
  /// **'Weekly quota left per hour'**
  String get quotaPace;

  /// No description provided for @quotaPaceDrain.
  ///
  /// In en, this message translates to:
  /// **'Use expiring quota one account at a time'**
  String get quotaPaceDrain;

  /// No description provided for @routeReceiving.
  ///
  /// In en, this message translates to:
  /// **'Receiving response'**
  String get routeReceiving;

  /// No description provided for @routeFirstToken.
  ///
  /// In en, this message translates to:
  /// **'First token'**
  String get routeFirstToken;

  /// No description provided for @routeQueued.
  ///
  /// In en, this message translates to:
  /// **'Queue time'**
  String get routeQueued;

  /// No description provided for @routeTierAsked.
  ///
  /// In en, this message translates to:
  /// **'Requested tier'**
  String get routeTierAsked;

  /// No description provided for @routeTierSent.
  ///
  /// In en, this message translates to:
  /// **'Sent tier'**
  String get routeTierSent;

  /// No description provided for @sentModel.
  ///
  /// In en, this message translates to:
  /// **'Model sent upstream'**
  String get sentModel;

  /// No description provided for @listedModelId.
  ///
  /// In en, this message translates to:
  /// **'Catalog model ID'**
  String get listedModelId;

  /// No description provided for @modelApi.
  ///
  /// In en, this message translates to:
  /// **'Upstream API'**
  String get modelApi;

  /// No description provided for @modelSpeed.
  ///
  /// In en, this message translates to:
  /// **'Service tier'**
  String get modelSpeed;

  /// No description provided for @inheritTier.
  ///
  /// In en, this message translates to:
  /// **'Inherit service tier'**
  String get inheritTier;

  /// No description provided for @offerFast.
  ///
  /// In en, this message translates to:
  /// **'Offer Fast to clients'**
  String get offerFast;

  /// No description provided for @offerFastHelp.
  ///
  /// In en, this message translates to:
  /// **'Enable Fast for a relay that supports it but omits it from the catalog. The default tier stays the same.'**
  String get offerFastHelp;

  /// No description provided for @clientSpeeds.
  ///
  /// In en, this message translates to:
  /// **'Client overrides'**
  String get clientSpeeds;

  /// No description provided for @memberSpeeds.
  ///
  /// In en, this message translates to:
  /// **'Member overrides'**
  String get memberSpeeds;

  /// No description provided for @tierUnavailable.
  ///
  /// In en, this message translates to:
  /// **'Unavailable with this API'**
  String get tierUnavailable;

  /// No description provided for @listedModelIdHelp.
  ///
  /// In en, this message translates to:
  /// **'Clients and route groups use this ID. Clear it to restore the provider’s original ID.'**
  String get listedModelIdHelp;

  /// No description provided for @sentModelHelp.
  ///
  /// In en, this message translates to:
  /// **'Use * for the catalog model ID. Clear this field to inherit the default. Applies to Chat, Responses and Messages, including token counts.'**
  String get sentModelHelp;

  /// No description provided for @usageCredits.
  ///
  /// In en, this message translates to:
  /// **'Credits used'**
  String get usageCredits;

  /// No description provided for @usageWebSearches.
  ///
  /// In en, this message translates to:
  /// **'Web searches'**
  String get usageWebSearches;

  /// No description provided for @usagePageReads.
  ///
  /// In en, this message translates to:
  /// **'Pages read'**
  String get usagePageReads;

  /// No description provided for @creditRate.
  ///
  /// In en, this message translates to:
  /// **'Credits per request'**
  String get creditRate;

  /// No description provided for @routeTierServed.
  ///
  /// In en, this message translates to:
  /// **'Reported tier'**
  String get routeTierServed;

  /// No description provided for @routeUpstreamStop.
  ///
  /// In en, this message translates to:
  /// **'Upstream stop reason'**
  String get routeUpstreamStop;

  /// No description provided for @routeCheap.
  ///
  /// In en, this message translates to:
  /// **'Lowest configured price'**
  String get routeCheap;

  /// No description provided for @keyRoutingFollow.
  ///
  /// In en, this message translates to:
  /// **'Use group strategy'**
  String get keyRoutingFollow;

  /// No description provided for @quotaDrain.
  ///
  /// In en, this message translates to:
  /// **'Use each account until exhausted'**
  String get quotaDrain;

  /// No description provided for @routeFree.
  ///
  /// In en, this message translates to:
  /// **'Free models first, then listed order'**
  String get routeFree;

  /// No description provided for @routeExpiring.
  ///
  /// In en, this message translates to:
  /// **'Free quota expiring soonest, then quota reset'**
  String get routeExpiring;

  /// No description provided for @routeFreeCheap.
  ///
  /// In en, this message translates to:
  /// **'Free quota expiring soonest, then lowest price'**
  String get routeFreeCheap;

  /// No description provided for @routeSmall.
  ///
  /// In en, this message translates to:
  /// **'Smallest fitting context'**
  String get routeSmall;

  /// No description provided for @routeFast.
  ///
  /// In en, this message translates to:
  /// **'Fastest recent streams'**
  String get routeFast;

  /// No description provided for @accountFirst.
  ///
  /// In en, this message translates to:
  /// **'Move to the top of the account list'**
  String get accountFirst;

  /// No description provided for @accountCap.
  ///
  /// In en, this message translates to:
  /// **'Maximum quota used'**
  String get accountCap;

  /// No description provided for @accountExcluded.
  ///
  /// In en, this message translates to:
  /// **'Excluded model IDs, one per line'**
  String get accountExcluded;

  /// No description provided for @accountPool.
  ///
  /// In en, this message translates to:
  /// **'Settings for all accounts in this plugin'**
  String get accountPool;

  /// No description provided for @accountAffinity.
  ///
  /// In en, this message translates to:
  /// **'Session affinity'**
  String get accountAffinity;

  /// No description provided for @accountPrefer.
  ///
  /// In en, this message translates to:
  /// **'Prefer the last account'**
  String get accountPrefer;

  /// No description provided for @accountSession.
  ///
  /// In en, this message translates to:
  /// **'Balance new sessions'**
  String get accountSession;

  /// No description provided for @accountStrict.
  ///
  /// In en, this message translates to:
  /// **'Keep the same account or return an error'**
  String get accountStrict;

  /// No description provided for @reportedTokens.
  ///
  /// In en, this message translates to:
  /// **'Reported tokens'**
  String get reportedTokens;

  /// No description provided for @modelProfiles.
  ///
  /// In en, this message translates to:
  /// **'Client model profiles'**
  String get modelProfiles;

  /// No description provided for @syncProfiles.
  ///
  /// In en, this message translates to:
  /// **'Sync model profiles'**
  String get syncProfiles;

  /// No description provided for @syncProviders.
  ///
  /// In en, this message translates to:
  /// **'Sync providers'**
  String get syncProviders;

  /// No description provided for @syncProvidersHelp.
  ///
  /// In en, this message translates to:
  /// **'Sync HTTPS API endpoints and model catalogs. New providers start disabled. Keys and sign-ins stay on this device. A different endpoint or a deletion on another device leaves your provider intact.'**
  String get syncProvidersHelp;

  /// No description provided for @syncProvidersSkipped.
  ///
  /// In en, this message translates to:
  /// **'Providers skipped because they are local, incompatible or missing on one device'**
  String get syncProvidersSkipped;

  /// No description provided for @syncSettings.
  ///
  /// In en, this message translates to:
  /// **'Sync gateway settings'**
  String get syncSettings;

  /// No description provided for @syncAgents.
  ///
  /// In en, this message translates to:
  /// **'Sync current models'**
  String get syncAgents;

  /// No description provided for @syncAgentsHelp.
  ///
  /// In en, this message translates to:
  /// **'Sync the selected model and supported thinking level for connected clients. Review changes before applying. Accounts and saved model lists stay separate.'**
  String get syncAgentsHelp;

  /// No description provided for @syncAgentsSkipped.
  ///
  /// In en, this message translates to:
  /// **'Clients with unavailable or private selections were skipped'**
  String get syncAgentsSkipped;

  /// No description provided for @syncAgentFiles.
  ///
  /// In en, this message translates to:
  /// **'Sync client preferences'**
  String get syncAgentFiles;

  /// No description provided for @syncAgentFilesHelp.
  ///
  /// In en, this message translates to:
  /// **'Merge supported preferences in existing Claude Code, Codex and Pi settings. Review permissions and sandbox changes before applying. Scheduled sync skips these changes. Accounts and models stay local.'**
  String get syncAgentFilesHelp;

  /// No description provided for @syncAgentFilesSkipped.
  ///
  /// In en, this message translates to:
  /// **'Skipped files and preferences'**
  String get syncAgentFilesSkipped;

  /// No description provided for @geminiGatewayHelp.
  ///
  /// In en, this message translates to:
  /// **'Save this model for agent gemini --saved. Gateway launches use a separate Gemini CLI profile and keep your Google sign-in settings intact.'**
  String get geminiGatewayHelp;

  /// No description provided for @agyGatewayHelp.
  ///
  /// In en, this message translates to:
  /// **'Save this model for agent agy --saved. Run agent agy without options to use your Google account. Your Antigravity CLI settings stay on this device.'**
  String get agyGatewayHelp;

  /// No description provided for @agySubagent.
  ///
  /// In en, this message translates to:
  /// **'Subagent model'**
  String get agySubagent;

  /// No description provided for @agyFastTools.
  ///
  /// In en, this message translates to:
  /// **'Batch workspace tools'**
  String get agyFastTools;

  /// No description provided for @agyFastToolsHelp.
  ///
  /// In en, this message translates to:
  /// **'For trusted projects. Antigravity CLI and desktop can search, read and edit files, run shell commands and add a project summary to new sessions. Restart Antigravity after changing this setting.'**
  String get agyFastToolsHelp;

  /// No description provided for @agyRequestedModel.
  ///
  /// In en, this message translates to:
  /// **'Use the model requested by agy'**
  String get agyRequestedModel;

  /// No description provided for @agySubagentHelp.
  ///
  /// In en, this message translates to:
  /// **'Routes built-in Gemini requests from subagents, swarm workers and the main session. If the route is unavailable or the key lacks access, the gateway keeps the requested model.'**
  String get agySubagentHelp;

  /// No description provided for @syncSettingsHelp.
  ///
  /// In en, this message translates to:
  /// **'Sync routing timeouts, media models and search preferences. Credentials, network access and privacy settings stay on this device.'**
  String get syncSettingsHelp;

  /// No description provided for @searchFallbacks.
  ///
  /// In en, this message translates to:
  /// **'Fallback search providers and models'**
  String get searchFallbacks;

  /// No description provided for @modelProfileName.
  ///
  /// In en, this message translates to:
  /// **'Profile name'**
  String get modelProfileName;

  /// No description provided for @modelProfileHelp.
  ///
  /// In en, this message translates to:
  /// **'Choose a list for each client. The first model is the default where supported. Applying a profile updates the selected clients’ configuration files.'**
  String get modelProfileHelp;

  /// No description provided for @applyModelProfile.
  ///
  /// In en, this message translates to:
  /// **'Apply profile'**
  String get applyModelProfile;

  /// No description provided for @tokenInput.
  ///
  /// In en, this message translates to:
  /// **'Input'**
  String get tokenInput;

  /// No description provided for @tokenOutput.
  ///
  /// In en, this message translates to:
  /// **'Output'**
  String get tokenOutput;

  /// No description provided for @tokenCache.
  ///
  /// In en, this message translates to:
  /// **'Cache read / write'**
  String get tokenCache;

  /// No description provided for @tokenRates.
  ///
  /// In en, this message translates to:
  /// **'USD per million tokens'**
  String get tokenRates;

  /// No description provided for @modelLimits.
  ///
  /// In en, this message translates to:
  /// **'Model settings'**
  String get modelLimits;

  /// No description provided for @contextWindow.
  ///
  /// In en, this message translates to:
  /// **'Context window'**
  String get contextWindow;

  /// No description provided for @outputLimit.
  ///
  /// In en, this message translates to:
  /// **'Maximum output tokens'**
  String get outputLimit;

  /// No description provided for @limitHelp.
  ///
  /// In en, this message translates to:
  /// **'Use a token count such as 128k or 1m. Clear a field to inherit its default.'**
  String get limitHelp;

  /// No description provided for @invalidLimit.
  ///
  /// In en, this message translates to:
  /// **'Enter 1–4,294,967,295 tokens.'**
  String get invalidLimit;

  /// No description provided for @usageAlias.
  ///
  /// In en, this message translates to:
  /// **'Usage alias'**
  String get usageAlias;

  /// No description provided for @usageAliasHelp.
  ///
  /// In en, this message translates to:
  /// **'Group usage under this model ID across providers. Each request keeps its own price. Clear to remove the alias.'**
  String get usageAliasHelp;

  /// No description provided for @largestWindow.
  ///
  /// In en, this message translates to:
  /// **'Largest member window'**
  String get largestWindow;

  /// No description provided for @smallestWindow.
  ///
  /// In en, this message translates to:
  /// **'Smallest member window'**
  String get smallestWindow;

  /// No description provided for @fixedWindow.
  ///
  /// In en, this message translates to:
  /// **'Custom window'**
  String get fixedWindow;

  /// No description provided for @compactAt.
  ///
  /// In en, this message translates to:
  /// **'Compact at (tokens)'**
  String get compactAt;

  /// No description provided for @longConversations.
  ///
  /// In en, this message translates to:
  /// **'Long conversations'**
  String get longConversations;

  /// No description provided for @compactHelp.
  ///
  /// In en, this message translates to:
  /// **'Model, provider and group thresholds take priority. Grok Build uses its own default under the shared automatic policy. Reapply saved profiles to update client files.'**
  String get compactHelp;

  /// No description provided for @compactPolicy.
  ///
  /// In en, this message translates to:
  /// **'Compaction policy'**
  String get compactPolicy;

  /// No description provided for @sharedPolicy.
  ///
  /// In en, this message translates to:
  /// **'Shared policy'**
  String get sharedPolicy;

  /// No description provided for @compactPercent.
  ///
  /// In en, this message translates to:
  /// **'Window used before compaction (%)'**
  String get compactPercent;

  /// No description provided for @percentRange.
  ///
  /// In en, this message translates to:
  /// **'Enter a whole number from 1 to 100.'**
  String get percentRange;

  /// No description provided for @defaultWindow.
  ///
  /// In en, this message translates to:
  /// **'Catalog default window'**
  String get defaultWindow;

  /// No description provided for @fullWindow.
  ///
  /// In en, this message translates to:
  /// **'Full available window'**
  String get fullWindow;

  /// No description provided for @clientWindows.
  ///
  /// In en, this message translates to:
  /// **'Client context windows'**
  String get clientWindows;

  /// No description provided for @clientWindowsHelp.
  ///
  /// In en, this message translates to:
  /// **'Set the window each client sees. Clear a field to inherit its default. Reapply saved profiles to update their files.'**
  String get clientWindowsHelp;

  /// No description provided for @catalogRates.
  ///
  /// In en, this message translates to:
  /// **'Catalog rates'**
  String get catalogRates;

  /// No description provided for @otelExport.
  ///
  /// In en, this message translates to:
  /// **'OTLP export'**
  String get otelExport;

  /// No description provided for @gatewayKeys.
  ///
  /// In en, this message translates to:
  /// **'Gateway keys'**
  String get gatewayKeys;

  /// No description provided for @keyAdd.
  ///
  /// In en, this message translates to:
  /// **'Add key'**
  String get keyAdd;

  /// No description provided for @keyGroups.
  ///
  /// In en, this message translates to:
  /// **'Account groups'**
  String get keyGroups;

  /// No description provided for @keyGroupExport.
  ///
  /// In en, this message translates to:
  /// **'Export encrypted backup'**
  String get keyGroupExport;

  /// No description provided for @keyGroupImport.
  ///
  /// In en, this message translates to:
  /// **'Import encrypted backup'**
  String get keyGroupImport;

  /// No description provided for @keyGroupSync.
  ///
  /// In en, this message translates to:
  /// **'Sync account groups'**
  String get keyGroupSync;

  /// No description provided for @keyGroupLocal.
  ///
  /// In en, this message translates to:
  /// **'Changes on this device'**
  String get keyGroupLocal;

  /// No description provided for @keyGroupRemote.
  ///
  /// In en, this message translates to:
  /// **'Changes in remote storage'**
  String get keyGroupRemote;

  /// No description provided for @keyGroupUnchanged.
  ///
  /// In en, this message translates to:
  /// **'No changes'**
  String get keyGroupUnchanged;

  /// No description provided for @routeServedModel.
  ///
  /// In en, this message translates to:
  /// **'Reported model {model}'**
  String routeServedModel(String model);

  /// No description provided for @keyAddGroup.
  ///
  /// In en, this message translates to:
  /// **'Add account group'**
  String get keyAddGroup;

  /// No description provided for @keyShareQuotas.
  ///
  /// In en, this message translates to:
  /// **'Allow local quota queries'**
  String get keyShareQuotas;

  /// No description provided for @keyShareMemory.
  ///
  /// In en, this message translates to:
  /// **'Allow reading and writing shared memory via MCP'**
  String get keyShareMemory;

  /// No description provided for @keyChatOnly.
  ///
  /// In en, this message translates to:
  /// **'List chat models only'**
  String get keyChatOnly;

  /// No description provided for @shareLan.
  ///
  /// In en, this message translates to:
  /// **'Share on the local network'**
  String get shareLan;

  /// No description provided for @keyAdmin.
  ///
  /// In en, this message translates to:
  /// **'Gateway administration'**
  String get keyAdmin;

  /// No description provided for @keyAdminLocal.
  ///
  /// In en, this message translates to:
  /// **'This computer only'**
  String get keyAdminLocal;

  /// No description provided for @keyAdminAny.
  ///
  /// In en, this message translates to:
  /// **'This computer and shared network'**
  String get keyAdminAny;

  /// No description provided for @keyAdminHelp.
  ///
  /// In en, this message translates to:
  /// **'Administrators can create keys, change budgets and edit routing and account groups.'**
  String get keyAdminHelp;

  /// No description provided for @keyReadOnly.
  ///
  /// In en, this message translates to:
  /// **'Read-only access'**
  String get keyReadOnly;

  /// No description provided for @keyReadOnlyHelp.
  ///
  /// In en, this message translates to:
  /// **'Allow usage, limits and permitted quota and activity queries only. Enabling this removes administrator and issuer roles.'**
  String get keyReadOnlyHelp;

  /// No description provided for @keyFollow.
  ///
  /// In en, this message translates to:
  /// **'Use gateway settings'**
  String get keyFollow;

  /// No description provided for @keyServiceTier.
  ///
  /// In en, this message translates to:
  /// **'OpenAI service tier'**
  String get keyServiceTier;

  /// No description provided for @keyTierFollow.
  ///
  /// In en, this message translates to:
  /// **'Use the requested tier'**
  String get keyTierFollow;

  /// No description provided for @keyTierStandard.
  ///
  /// In en, this message translates to:
  /// **'Standard'**
  String get keyTierStandard;

  /// No description provided for @keyAliases.
  ///
  /// In en, this message translates to:
  /// **'Model aliases'**
  String get keyAliases;

  /// No description provided for @keyAliasesHelp.
  ///
  /// In en, this message translates to:
  /// **'Give a model or group a name for this key. Permissions and budgets still apply to the original target.'**
  String get keyAliasesHelp;

  /// No description provided for @keyAliasAdd.
  ///
  /// In en, this message translates to:
  /// **'Choose a model or group to name'**
  String get keyAliasAdd;

  /// No description provided for @keyAliasName.
  ///
  /// In en, this message translates to:
  /// **'Name shown to the client'**
  String get keyAliasName;

  /// No description provided for @keyAliasInvalid.
  ///
  /// In en, this message translates to:
  /// **'Choose an allowed target and a unique name of up to 120 bytes without spaces or patterns.'**
  String get keyAliasInvalid;

  /// No description provided for @keyConcurrency.
  ///
  /// In en, this message translates to:
  /// **'Concurrent requests'**
  String get keyConcurrency;

  /// No description provided for @providerLimits.
  ///
  /// In en, this message translates to:
  /// **'Request limits'**
  String get providerLimits;

  /// No description provided for @providerLimitsHelp.
  ///
  /// In en, this message translates to:
  /// **'Each account or API key shares its limits across all models. Leave fields blank to use plugin defaults where available. Enter 0 to remove a limit.'**
  String get providerLimitsHelp;

  /// No description provided for @providerRpm.
  ///
  /// In en, this message translates to:
  /// **'Requests per minute'**
  String get providerRpm;

  /// No description provided for @providerActiveAccounts.
  ///
  /// In en, this message translates to:
  /// **'Accounts in use at once'**
  String get providerActiveAccounts;

  /// No description provided for @providerQueueSize.
  ///
  /// In en, this message translates to:
  /// **'Queued requests'**
  String get providerQueueSize;

  /// No description provided for @providerQueueWait.
  ///
  /// In en, this message translates to:
  /// **'Queue timeout (seconds)'**
  String get providerQueueWait;

  /// No description provided for @providerOverridesHelp.
  ///
  /// In en, this message translates to:
  /// **'Set concurrency for individual accounts or keys. Leave blank to inherit the provider limit or enter 0 for unlimited requests.'**
  String get providerOverridesHelp;

  /// No description provided for @keyConcurrencyHelp.
  ///
  /// In en, this message translates to:
  /// **'Enter 1–1,000 or leave blank for no limit. Extra requests wait in order until a response finishes.'**
  String get keyConcurrencyHelp;

  /// No description provided for @keySessions.
  ///
  /// In en, this message translates to:
  /// **'Active conversations'**
  String get keySessions;

  /// No description provided for @keySessionsHelp.
  ///
  /// In en, this message translates to:
  /// **'Enter 1–1,000 or leave blank for no limit. At the limit, existing conversations can continue. Inactive conversations expire after 30 minutes.'**
  String get keySessionsHelp;

  /// No description provided for @keyTemporary.
  ///
  /// In en, this message translates to:
  /// **'Temporary key'**
  String get keyTemporary;

  /// No description provided for @keyMinutes.
  ///
  /// In en, this message translates to:
  /// **'Lifetime in minutes (1–43,200)'**
  String get keyMinutes;

  /// No description provided for @keyExpiry.
  ///
  /// In en, this message translates to:
  /// **'Expires'**
  String get keyExpiry;

  /// No description provided for @keyParent.
  ///
  /// In en, this message translates to:
  /// **'Issuing key'**
  String get keyParent;

  /// No description provided for @keyIssuer.
  ///
  /// In en, this message translates to:
  /// **'Allow issuing temporary keys'**
  String get keyIssuer;

  /// No description provided for @keyIssuerHelp.
  ///
  /// In en, this message translates to:
  /// **'Temporary keys inherit the issuing key’s permissions and share its budgets. Additional limits apply to each key separately.'**
  String get keyIssuerHelp;

  /// No description provided for @shareLanHelp.
  ///
  /// In en, this message translates to:
  /// **'Listen on all interfaces over HTTP. Remote clients need a named gateway key.'**
  String get shareLanHelp;

  /// No description provided for @allowedIps.
  ///
  /// In en, this message translates to:
  /// **'Allowed IPs or CIDR ranges, one per line (empty allows all)'**
  String get allowedIps;

  /// No description provided for @keyExclude.
  ///
  /// In en, this message translates to:
  /// **'Exclude the next selection'**
  String get keyExclude;

  /// No description provided for @keyNoModels.
  ///
  /// In en, this message translates to:
  /// **'Deny all models'**
  String get keyNoModels;

  /// No description provided for @keyNoMcp.
  ///
  /// In en, this message translates to:
  /// **'Deny all MCP servers'**
  String get keyNoMcp;

  /// No description provided for @mcpRouterHelp.
  ///
  /// In en, this message translates to:
  /// **'Authenticated clients can run library tools, including local commands. Limit access per key. Saving updates supported project files automatically. Routed projects require a fixed port.'**
  String get mcpRouterHelp;

  /// No description provided for @keyLimits.
  ///
  /// In en, this message translates to:
  /// **'Usage limits'**
  String get keyLimits;

  /// No description provided for @keyResetLimit.
  ///
  /// In en, this message translates to:
  /// **'Reset usage'**
  String get keyResetLimit;

  /// No description provided for @keyAddLimit.
  ///
  /// In en, this message translates to:
  /// **'Add a limit'**
  String get keyAddLimit;

  /// No description provided for @keyReserved.
  ///
  /// In en, this message translates to:
  /// **'Reserved {amount}'**
  String keyReserved(String amount);

  /// No description provided for @keyAccountWindow.
  ///
  /// In en, this message translates to:
  /// **'Account quota window'**
  String get keyAccountWindow;

  /// No description provided for @keyCustom.
  ///
  /// In en, this message translates to:
  /// **'Existing client key (optional)'**
  String get keyCustom;

  /// No description provided for @keyCustomHelp.
  ///
  /// In en, this message translates to:
  /// **'Leave blank to generate a key. Use 8–256 printable ASCII characters without spaces or the sk-forge- prefix.'**
  String get keyCustomHelp;

  /// No description provided for @keyCountCache.
  ///
  /// In en, this message translates to:
  /// **'Count cache reads'**
  String get keyCountCache;

  /// No description provided for @keyPeriodHelp.
  ///
  /// In en, this message translates to:
  /// **'Choose a window or enter an interval in hours (5h) or days (10d). Set a token cap, a cost cap or both. All active limits apply.'**
  String get keyPeriodHelp;

  /// No description provided for @keyRename.
  ///
  /// In en, this message translates to:
  /// **'Rename'**
  String get keyRename;

  /// No description provided for @rotateKey.
  ///
  /// In en, this message translates to:
  /// **'Rotate key'**
  String get rotateKey;

  /// No description provided for @rotateKeyHelp.
  ///
  /// In en, this message translates to:
  /// **'The current credential will stop working for new requests.'**
  String get rotateKeyHelp;

  /// No description provided for @keyAccounts.
  ///
  /// In en, this message translates to:
  /// **'Allowed accounts'**
  String get keyAccounts;

  /// No description provided for @keyAll.
  ///
  /// In en, this message translates to:
  /// **'Unrestricted'**
  String get keyAll;

  /// No description provided for @keyOnce.
  ///
  /// In en, this message translates to:
  /// **'Copy this key now. It can only be displayed once.'**
  String get keyOnce;

  /// No description provided for @keyScopeHelp.
  ///
  /// In en, this message translates to:
  /// **'An empty list allows all. A group grants access through that group. Account restrictions also apply to fallback requests.'**
  String get keyScopeHelp;

  /// No description provided for @otelHelp.
  ///
  /// In en, this message translates to:
  /// **'Send request timing, model and provider IDs, client type, status, token counts and estimated costs to a collector. Prompts, replies, session IDs and account names stay local.'**
  String get otelHelp;

  /// No description provided for @otelEndpoint.
  ///
  /// In en, this message translates to:
  /// **'Collector base URL'**
  String get otelEndpoint;

  /// No description provided for @otelInvalid.
  ///
  /// In en, this message translates to:
  /// **'Enter an HTTP or HTTPS URL without credentials, query or fragment.'**
  String get otelInvalid;

  /// No description provided for @otelMetrics.
  ///
  /// In en, this message translates to:
  /// **'Export latency and token histograms'**
  String get otelMetrics;

  /// No description provided for @otelFailures.
  ///
  /// In en, this message translates to:
  /// **'Incomplete OTLP exports'**
  String get otelFailures;

  /// No description provided for @cacheReadPrice.
  ///
  /// In en, this message translates to:
  /// **'Cache read'**
  String get cacheReadPrice;

  /// No description provided for @cacheWritePrice.
  ///
  /// In en, this message translates to:
  /// **'Cache write'**
  String get cacheWritePrice;

  /// No description provided for @cacheWriteHour.
  ///
  /// In en, this message translates to:
  /// **'Cache write (1 hour)'**
  String get cacheWriteHour;

  /// No description provided for @contextRate.
  ///
  /// In en, this message translates to:
  /// **'Long-context price'**
  String get contextRate;

  /// No description provided for @contextAbove.
  ///
  /// In en, this message translates to:
  /// **'Input tokens above'**
  String get contextAbove;

  /// No description provided for @invalidPriceThreshold.
  ///
  /// In en, this message translates to:
  /// **'Enter a positive whole number not used by another tier.'**
  String get invalidPriceThreshold;

  /// No description provided for @priceStart.
  ///
  /// In en, this message translates to:
  /// **'Start'**
  String get priceStart;

  /// No description provided for @priceEnd.
  ///
  /// In en, this message translates to:
  /// **'End'**
  String get priceEnd;

  /// No description provided for @priceMultiplier.
  ///
  /// In en, this message translates to:
  /// **'Price multiplier'**
  String get priceMultiplier;

  /// No description provided for @priceWindow.
  ///
  /// In en, this message translates to:
  /// **'Rate window (UTC)'**
  String get priceWindow;

  /// No description provided for @priceWindowHelp.
  ///
  /// In en, this message translates to:
  /// **'The first matching window multiplies the provider rate. Leave days or models empty to include all. Overnight windows start on the selected day.'**
  String get priceWindowHelp;

  /// No description provided for @tokenReasoning.
  ///
  /// In en, this message translates to:
  /// **'Reasoning'**
  String get tokenReasoning;

  /// No description provided for @estimatedCost.
  ///
  /// In en, this message translates to:
  /// **'Estimated cost'**
  String get estimatedCost;

  /// No description provided for @usageBreakdown.
  ///
  /// In en, this message translates to:
  /// **'Usage breakdown'**
  String get usageBreakdown;

  /// No description provided for @bySession.
  ///
  /// In en, this message translates to:
  /// **'By session'**
  String get bySession;

  /// No description provided for @byAccount.
  ///
  /// In en, this message translates to:
  /// **'By provider and account'**
  String get byAccount;

  /// No description provided for @byModel.
  ///
  /// In en, this message translates to:
  /// **'By model'**
  String get byModel;

  /// No description provided for @contextUsed.
  ///
  /// In en, this message translates to:
  /// **'Context used'**
  String get contextUsed;

  /// No description provided for @affinityDefault.
  ///
  /// In en, this message translates to:
  /// **'Use provider settings'**
  String get affinityDefault;

  /// No description provided for @affinityTurn.
  ///
  /// In en, this message translates to:
  /// **'Keep the route for one turn'**
  String get affinityTurn;

  /// No description provided for @affinityStrict.
  ///
  /// In en, this message translates to:
  /// **'Keep the route or return an error'**
  String get affinityStrict;

  /// No description provided for @usageHistory.
  ///
  /// In en, this message translates to:
  /// **'Local usage history'**
  String get usageHistory;

  /// No description provided for @syncUsage.
  ///
  /// In en, this message translates to:
  /// **'Sync usage'**
  String get syncUsage;

  /// No description provided for @syncUsageHelp.
  ///
  /// In en, this message translates to:
  /// **'Enable local usage history first. WebDAV or S3 stores encrypted daily files for 90 days. Share API providers, models, client names, times, status, token counts, costs and quota readings. Personal subscriptions, prompts, keys and sessions stay on this device.'**
  String get syncUsageHelp;

  /// No description provided for @sharedUsage.
  ///
  /// In en, this message translates to:
  /// **'Usage across devices'**
  String get sharedUsage;

  /// No description provided for @byDevice.
  ///
  /// In en, this message translates to:
  /// **'By device'**
  String get byDevice;

  /// No description provided for @thisDevice.
  ///
  /// In en, this message translates to:
  /// **'This device'**
  String get thisDevice;

  /// No description provided for @quotaHistory.
  ///
  /// In en, this message translates to:
  /// **'Quota history'**
  String get quotaHistory;

  /// No description provided for @noQuotaHistory.
  ///
  /// In en, this message translates to:
  /// **'No quota readings in the last 45 days.'**
  String get noQuotaHistory;

  /// No description provided for @usageHistoryHelp.
  ///
  /// In en, this message translates to:
  /// **'Store request metadata and token counts for 30 days. Session IDs are hashed.'**
  String get usageHistoryHelp;

  /// No description provided for @usageDays.
  ///
  /// In en, this message translates to:
  /// **'Last {days} days'**
  String usageDays(int days);

  /// No description provided for @usageCounts.
  ///
  /// In en, this message translates to:
  /// **'{requests, plural, =1 {1 request} other {{requests} requests}} · {retried} recovered on retry · {failed} failed · {cancelled} cancelled'**
  String usageCounts(int requests, int retried, int failed, int cancelled);

  /// No description provided for @usageIncomplete.
  ///
  /// In en, this message translates to:
  /// **'Missing or unreadable records'**
  String get usageIncomplete;

  /// No description provided for @usageOther.
  ///
  /// In en, this message translates to:
  /// **'Other entries'**
  String get usageOther;

  /// No description provided for @routeBodyError.
  ///
  /// In en, this message translates to:
  /// **'{kind, select, cancelled {Response cancelled} incomplete {Incomplete response} other {Response failed}}'**
  String routeBodyError(String kind);

  /// No description provided for @byProviderKey.
  ///
  /// In en, this message translates to:
  /// **'By upstream key'**
  String get byProviderKey;

  /// No description provided for @byDay.
  ///
  /// In en, this message translates to:
  /// **'By day'**
  String get byDay;

  /// No description provided for @restoreRedactions.
  ///
  /// In en, this message translates to:
  /// **'Restore masked values in replies and tool arguments'**
  String get restoreRedactions;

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
  /// **'Sign in through Codex to use ChatGPT on this device. Named gateway keys cannot use this account.'**
  String get chatgptSubscriptionHelp;

  /// No description provided for @chatgptConnect.
  ///
  /// In en, this message translates to:
  /// **'Connect ChatGPT'**
  String get chatgptConnect;

  /// No description provided for @codexLocalFound.
  ///
  /// In en, this message translates to:
  /// **'ChatGPT sign-in detected in Codex'**
  String get codexLocalFound;

  /// No description provided for @codexLocalAdd.
  ///
  /// In en, this message translates to:
  /// **'Add existing subscription'**
  String get codexLocalAdd;

  /// No description provided for @codexLocalLinked.
  ///
  /// In en, this message translates to:
  /// **'Connected to local Codex'**
  String get codexLocalLinked;

  /// No description provided for @codexLocalHelp.
  ///
  /// In en, this message translates to:
  /// **'Use your Codex ChatGPT quota on this device as the local owner. Disconnecting keeps Codex signed in.'**
  String get codexLocalHelp;

  /// No description provided for @codexLocalUnavailable.
  ///
  /// In en, this message translates to:
  /// **'The linked account changed or signed out. Sign back in to Codex or disconnect to add the current account.'**
  String get codexLocalUnavailable;

  /// No description provided for @codexLocalMissing.
  ///
  /// In en, this message translates to:
  /// **'No ChatGPT sign-in detected. Sign in to Codex and reload, or sign in separately here.'**
  String get codexLocalMissing;

  /// No description provided for @codexLocalCheckFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t check your Codex sign-in. Reload or sign in separately here.'**
  String get codexLocalCheckFailed;

  /// No description provided for @chatgptConnected.
  ///
  /// In en, this message translates to:
  /// **'A local Codex profile is configured. Refresh Models to check your current access.'**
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

  /// No description provided for @antigravitySubscriptionHelp.
  ///
  /// In en, this message translates to:
  /// **'Use your Google account in the official CLI. To use gateway models, select Antigravity CLI in Quick client setup.'**
  String get antigravitySubscriptionHelp;

  /// No description provided for @agyDisconnectProfile.
  ///
  /// In en, this message translates to:
  /// **'Sign out of the previous profile'**
  String get agyDisconnectProfile;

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

  /// No description provided for @routingTemplates.
  ///
  /// In en, this message translates to:
  /// **'Routing templates'**
  String get routingTemplates;

  /// No description provided for @templateHelp.
  ///
  /// In en, this message translates to:
  /// **'The group follows catalog changes until you edit its members, strategy, rules or classifier.'**
  String get templateHelp;

  /// No description provided for @templateName.
  ///
  /// In en, this message translates to:
  /// **'Group name (optional)'**
  String get templateName;

  /// No description provided for @templateClassifier.
  ///
  /// In en, this message translates to:
  /// **'Classifier'**
  String get templateClassifier;

  /// No description provided for @templateSmart.
  ///
  /// In en, this message translates to:
  /// **'Route by task complexity'**
  String get templateSmart;

  /// No description provided for @templateThrifty.
  ///
  /// In en, this message translates to:
  /// **'Low cost first, upgrade for high reasoning'**
  String get templateThrifty;

  /// No description provided for @templateSteady.
  ///
  /// In en, this message translates to:
  /// **'Fall back across providers'**
  String get templateSteady;

  /// No description provided for @templatePlan.
  ///
  /// In en, this message translates to:
  /// **'Use subscriptions and token plans first'**
  String get templatePlan;

  /// No description provided for @templateFast.
  ///
  /// In en, this message translates to:
  /// **'Try the fastest provider first'**
  String get templateFast;

  /// No description provided for @templateEven.
  ///
  /// In en, this message translates to:
  /// **'Rotate providers for the same model'**
  String get templateEven;

  /// No description provided for @templateNeedsProviders.
  ///
  /// In en, this message translates to:
  /// **'Add chat models from at least two providers.'**
  String get templateNeedsProviders;

  /// No description provided for @templateNeedsCheap.
  ///
  /// In en, this message translates to:
  /// **'Add a lower-cost chat model.'**
  String get templateNeedsCheap;

  /// No description provided for @templateNeedsPlan.
  ///
  /// In en, this message translates to:
  /// **'Add a subscription or token plan.'**
  String get templateNeedsPlan;

  /// No description provided for @templateNeedsClassifier.
  ///
  /// In en, this message translates to:
  /// **'Add a model that supports classification.'**
  String get templateNeedsClassifier;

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

  /// No description provided for @providerPresets.
  ///
  /// In en, this message translates to:
  /// **'API providers'**
  String get providerPresets;

  /// No description provided for @searchProviders.
  ///
  /// In en, this message translates to:
  /// **'Search configured providers'**
  String get searchProviders;

  /// No description provided for @noMatchingProviders.
  ///
  /// In en, this message translates to:
  /// **'No providers match your search.'**
  String get noMatchingProviders;

  /// No description provided for @providerModelCount.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, one{1 model} other{{count} models}}'**
  String providerModelCount(int count);

  /// No description provided for @providerRouting.
  ///
  /// In en, this message translates to:
  /// **'Route requests through {id}'**
  String providerRouting(String id);

  /// No description provided for @webVerifiedStatus.
  ///
  /// In en, this message translates to:
  /// **'Sign-in verified'**
  String get webVerifiedStatus;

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

  /// No description provided for @directApi.
  ///
  /// In en, this message translates to:
  /// **'Direct API'**
  String get directApi;

  /// No description provided for @directApiHelp.
  ///
  /// In en, this message translates to:
  /// **'Use a provider’s published API for routine gateway traffic. Set up its API credentials and billing separately from a website account.'**
  String get directApiHelp;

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

  /// No description provided for @agentReview.
  ///
  /// In en, this message translates to:
  /// **'Web review'**
  String get agentReview;

  /// No description provided for @agentReviewGoal.
  ///
  /// In en, this message translates to:
  /// **'Review goal'**
  String get agentReviewGoal;

  /// No description provided for @agentReviewExcerpt.
  ///
  /// In en, this message translates to:
  /// **'Code excerpt'**
  String get agentReviewExcerpt;

  /// No description provided for @agentReviewFormat.
  ///
  /// In en, this message translates to:
  /// **'Response format (optional)'**
  String get agentReviewFormat;

  /// No description provided for @agentReviewPrivacy.
  ///
  /// In en, this message translates to:
  /// **'Check the redacted preview before copying. Submit it yourself in your browser. No browser credentials are read.'**
  String get agentReviewPrivacy;

  /// No description provided for @agentReviewCopy.
  ///
  /// In en, this message translates to:
  /// **'Copy request'**
  String get agentReviewCopy;

  /// No description provided for @agentReviewReply.
  ///
  /// In en, this message translates to:
  /// **'Paste the web reply'**
  String get agentReviewReply;

  /// No description provided for @agentReviewImport.
  ///
  /// In en, this message translates to:
  /// **'Import and continue'**
  String get agentReviewImport;

  /// No description provided for @agentReviewSkip.
  ///
  /// In en, this message translates to:
  /// **'Skip web review'**
  String get agentReviewSkip;

  /// No description provided for @agentReviewDiscard.
  ///
  /// In en, this message translates to:
  /// **'Discard review'**
  String get agentReviewDiscard;

  /// No description provided for @agentReviewPause.
  ///
  /// In en, this message translates to:
  /// **'Pause'**
  String get agentReviewPause;

  /// No description provided for @agentReviewResume.
  ///
  /// In en, this message translates to:
  /// **'Retry model'**
  String get agentReviewResume;

  /// No description provided for @agentReviewSaved.
  ///
  /// In en, this message translates to:
  /// **'Reply saved locally. Retrying may incur another charge.'**
  String get agentReviewSaved;

  /// No description provided for @agentReviewContext.
  ///
  /// In en, this message translates to:
  /// **'Encrypted on this device. Continuing sends the brief and session context to the selected model.'**
  String get agentReviewContext;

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

  /// No description provided for @routeRequests.
  ///
  /// In en, this message translates to:
  /// **'Requests recorded'**
  String get routeRequests;

  /// No description provided for @routeInProgress.
  ///
  /// In en, this message translates to:
  /// **'In progress'**
  String get routeInProgress;

  /// No description provided for @routeAdditionalAttempts.
  ///
  /// In en, this message translates to:
  /// **'Additional attempts'**
  String get routeAdditionalAttempts;

  /// No description provided for @routeFailedRequests.
  ///
  /// In en, this message translates to:
  /// **'Failed requests'**
  String get routeFailedRequests;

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
