// ignore: unused_import
import 'package:intl/intl.dart' as intl;

import 'app_localizations.dart';

// ignore_for_file: type=lint

/// The translations for Japanese (`ja`).
class AppLocalizationsJa extends AppLocalizations {
  AppLocalizationsJa([String locale = 'ja']) : super(locale);

  @override
  String get subscriptionUsage => 'サブスクリプションの使用状況';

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
  String get subscriptionCliMissing =>
      'The official CLI was not found. Install it, then select Reload to connect your account.';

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
  String get agyLaunchFailed =>
      'Could not open a terminal. Run agy in your terminal, then enter /usage.';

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
  String get noSubscriptionUsage => 'このキーの使用期間は報告されていません。';

  @override
  String quotaUsed(String amount) {
    return '$amount 使用済み';
  }

  @override
  String quotaBalance(String amount) {
    return '残高：$amount';
  }

  @override
  String quotaReset(String time) {
    return '$time にリセット';
  }

  @override
  String get quotaSeparate => '個別枠または超過分の課金';

  @override
  String quotaWindow(String kind) {
    String _temp0 = intl.Intl.selectLogic(kind, {
      'allowance': '利用枠',
      'month': '月間',
      'session': 'セッション上限',
      'extra': '追加利用',
      'monthly': '月間クレジット',
      'purchased': '購入済みクレジット',
      'free': '無料クレジット',
      'credits': 'クレジット',
      'videos': '本',
      'other': '利用枠',
    });
    return '$_temp0';
  }

  @override
  String quotaDuration(String unit, String amount) {
    String _temp0 = intl.Intl.selectLogic(unit, {
      'days': '$amount日',
      'hours': '$amount時間',
      'other': '$amount分',
    });
    return '$_temp0';
  }

  @override
  String get memorySync => 'WebDAV メモリ同期';

  @override
  String get memorySyncUrl => 'WebDAV フォルダーまたはバックアップの URL';

  @override
  String get memorySyncUser => 'WebDAV ユーザー名（任意）';

  @override
  String get memorySyncPassword => 'WebDAV パスワード';

  @override
  String get memorySyncPassphrase => 'バックアップのパスフレーズ';

  @override
  String get memorySyncPreview => 'プレビュー';

  @override
  String get memorySyncApply => '同期を適用';

  @override
  String get memorySyncComplete => '同期が完了しました';

  @override
  String memorySyncChanges(
    String downloaded,
    String updated,
    String removed,
    String uploaded,
  ) {
    return 'ダウンロード $downloaded 件 · 更新 $updated 件 · 削除 $removed 件 · アップロード $uploaded 件';
  }

  @override
  String get memoryTidy => '夜間のメモリ整理';

  @override
  String get memoryTidyHelp =>
      '有効にすると、現地時刻の午前3時以降に整理が始まります。重複したメモや古くなったメモを見つけるため、保存済みメモリを選択したモデルルートに送信します。手書きや固定済みのメモリは保護されます。';

  @override
  String get memoryTidyRun => '今すぐ整理';

  @override
  String get memoryTidyUndo => '前回の整理を取り消す';

  @override
  String memoryTidyChanged(String count) {
    return '変更したメモリ（$count件）';
  }

  @override
  String memoryTidyRestored(String count) {
    return '取り消した変更（$count件）';
  }

  @override
  String get interfaceFont => '表示フォント';

  @override
  String get importSlashCommands => 'スラッシュコマンドをインポート';

  @override
  String get commandImportSource => 'Markdown または TOML ファイル、ローカルフォルダー、Git URL';

  @override
  String get commandChooseFile => 'コマンドファイルを選択';

  @override
  String get projectHookAssignment => 'プロジェクトへのフックの割り当てを編集';

  @override
  String get sharedSubagents => '共有サブエージェント';

  @override
  String get importSubagents => 'サブエージェントをインポート';

  @override
  String get subagentImportSource => 'Markdown ファイル、ローカルフォルダ、または Git URL';

  @override
  String get subagentChooseFile => 'Markdown ファイルを選択';

  @override
  String get subagentChooseFolder => 'ソースフォルダを選択';

  @override
  String get subagentScanSource => 'ソースをスキャン';

  @override
  String get subagentImportTruncated =>
      'ソースの一部だけをスキャンしました。範囲の狭いフォルダを選ぶと、残りのファイルを確認できます。';

  @override
  String subagentImportStatus(String status) {
    String _temp0 = intl.Intl.selectLogic(status, {
      'update': '更新あり',
      'unchanged': 'インポート済み',
      'edited': 'ローカルの編集を保持',
      'other': '',
    });
    return '$_temp0';
  }

  @override
  String get findNativeResources => '既存のファイルを探す';

  @override
  String get noNativeResources => '既存のファイルが見つかりませんでした';

  @override
  String get nativeResourceScanLimit => '見つかった最初の 512 件を表示しています。';

  @override
  String get adoptResourceDetails =>
      'Crabforge はこのファイルを現在の場所で管理します。クライアントへの割り当てを解除すると、変更されていないファイルが削除されることがあります。';

  @override
  String get agentSubagents => 'サブエージェント';

  @override
  String get agentCommands => 'スラッシュコマンド';

  @override
  String get addSubagent => 'サブエージェントを追加';

  @override
  String get addSlashCommand => 'スラッシュコマンドを追加';

  @override
  String get resourceUserScope => 'ユーザープロファイル';

  @override
  String get noAgentResources => '保存された項目がありません';

  @override
  String get resourcePlacements => '公開の詳細';

  @override
  String get agentResourceName => '名前';

  @override
  String get agentResourceDescription => '説明';

  @override
  String get agentResourcePrompt => 'プロンプト';

  @override
  String get resourceSkillNames => 'スキル名（1 行に 1 件）';

  @override
  String get resourceMcpNames => 'MCP サーバー名（1 行に 1 件）';

  @override
  String get commandArgumentHelp =>
      'すべての引数には \$ARGUMENTS、対応クライアントで個別の引数には \$1、\$2 などを使用します。';

  @override
  String get agentHooks => 'フック';

  @override
  String get addHook => 'フックを追加';

  @override
  String get editHook => 'フックを編集';

  @override
  String get adoptHook => 'フックを引き継ぐ';

  @override
  String get noHooks => '保存済みのフックはありません';

  @override
  String get installedHooks => 'クライアント設定のフック';

  @override
  String get removeInstalledHook => 'インストール済みフックを削除';

  @override
  String get hookBackups => 'フックのバックアップ';

  @override
  String get restoreHookBackup => 'フックのバックアップを復元';

  @override
  String get hookBackupRestored => '復元済み';

  @override
  String get hookBackupChanged => 'クライアント設定が変更されています';

  @override
  String get hookBackupUnavailable => '元のプロファイルまたはファイルを利用できません';

  @override
  String get hookName => 'フック名';

  @override
  String get hookDescription => '説明（任意）';

  @override
  String get hookEvent => 'イベント';

  @override
  String get hookMatcher => '一致条件';

  @override
  String get hookAllTools => 'すべてのツール';

  @override
  String get hookShellTool => 'シェルコマンド';

  @override
  String get hookEditTool => 'ファイル編集';

  @override
  String get hookCommand => 'クライアントが実行するコマンド';

  @override
  String get hookTimeout => 'タイムアウト秒数（任意）';

  @override
  String get hookTurnEnd => 'ターン終了';

  @override
  String get hookAfterTool => 'ツール使用後';

  @override
  String get hookBeforeTool => 'ツール使用前';

  @override
  String get hookPrompt => 'プロンプト送信時';

  @override
  String get hookSessionStart => 'セッション開始';

  @override
  String get hookExisting => '同じフックが既にあります';

  @override
  String get hookConflict => '既存のフックを保持しました';

  @override
  String get agentEnvironment => '環境変数';

  @override
  String get noEnvironmentVariables => '保存済みの変数がありません';

  @override
  String get addVariable => '変数を追加';

  @override
  String get editVariable => '変数を編集';

  @override
  String get variableName => '変数名';

  @override
  String get variableValue => '値';

  @override
  String get showVariableValue => '値を表示';

  @override
  String get hideVariableValue => '値を非表示';

  @override
  String get nativeVariableExists => '設定済み';

  @override
  String get nativeVariableConflict => '既存の値を保持しました';

  @override
  String get memoryLibrary => 'メモリ';

  @override
  String get agentRules => 'ルール';

  @override
  String get agentSkills => 'スキル';

  @override
  String get importSkill => 'スキルをインポート';

  @override
  String get applySkills => 'スキルを適用';

  @override
  String get noSkills => 'インポート済みのスキルはありません';

  @override
  String get editSkill => 'スキルの割り当てを編集';

  @override
  String get skillSourceFolder => 'ローカルフォルダーまたは Git URL';

  @override
  String get checkSkillUpdate => '更新を確認';

  @override
  String get browseRepositorySkills => 'ソース内のスキルを表示';

  @override
  String get noRepositorySkills => 'このソースにはほかにインポートできるスキルがありません。';

  @override
  String get dismissSkillCandidate => 'スキルを非表示';

  @override
  String get skillUpToDate => 'スキルファイルは最新です。';

  @override
  String get skillUpdateAvailable => '新しいスキルファイルがあります。ファイルを再インポートして適用できます。';

  @override
  String get skillRemovedUpstream => '選択したフォルダーに SKILL.md がありません。';

  @override
  String get installedSkills => 'インストール済みのスキル';

  @override
  String get adoptSkill => 'Crabforge で管理する';

  @override
  String get adoptSkillHint =>
      'Crabforge はファイルのコピーを保存し、このフォルダーを管理します。割り当てを解除すると、変更のないフォルダーが削除されることがあります。';

  @override
  String get mcpLibrary => 'MCP ライブラリ';

  @override
  String get assignMcpServer => 'このプロジェクトに割り当てる';

  @override
  String get unassignMcpServer => 'このプロジェクトへの割り当てを解除';

  @override
  String get syncMcpLibrary => '割り当てを同期';

  @override
  String get refreshSkill => 'ファイルを再インポート';

  @override
  String get projectMcp => 'プロジェクト MCP';

  @override
  String get addMcpServer => 'MCP サーバーを追加';

  @override
  String get editMcpServer => 'MCP サーバーを編集';

  @override
  String get noMcpServers => 'MCP サーバーが設定されていません';

  @override
  String get mcpServerName => 'サーバー名';

  @override
  String get addRule => 'ルールを追加';

  @override
  String get editRule => 'ルールを編集';

  @override
  String get syncRules => 'ルールを適用';

  @override
  String get noRules => '保存済みのルールはありません';

  @override
  String get ruleName => 'ルール名';

  @override
  String get ruleBody => 'Markdown 形式の指示';

  @override
  String get rulePaths => 'パスのパターン（任意、1 行に 1 つ）';

  @override
  String get ruleRequired => 'この項目は必須です。';

  @override
  String ruleStatus(String value) {
    String _temp0 = intl.Intl.selectLogic(value, {
      'applied': '適用済み',
      'pending': '保留中',
      'removed': '削除済み',
      'conflict': '既存のファイルを保持',
      'other': '適用できませんでした',
    });
    return '$_temp0';
  }

  @override
  String get agentSessions => 'ローカルセッション';

  @override
  String get allAgents => 'すべてのエージェント';

  @override
  String get noAgentSessions => 'ローカルセッションが見つかりません';

  @override
  String unreadableSessions(int count) {
    return '読み取れないセッションファイル（$count）';
  }

  @override
  String get copySessionId => 'セッション ID をコピー';

  @override
  String get sessionWorkingFolder => '作業フォルダー';

  @override
  String get sessionProfileFolder => 'プロファイルフォルダー';

  @override
  String get distillTitle => '記憶を抽出';

  @override
  String get distillPreview =>
      '選択したモデルルートに送信する前に、下のユーザーメッセージを確認してください。新しい記憶は確認待ちとして保存されます。';

  @override
  String get distillSend => 'モデルに送信';

  @override
  String get distillEmpty => '新しい記憶の候補はありません。';

  @override
  String get memorySourceQuote => 'セッションからの引用';

  @override
  String get agentInstructions => 'ユーザー指示';

  @override
  String get agentMemoryDigest => 'ユーザーメモリ';

  @override
  String get agentMemoryDigestHelp =>
      '公開すると、グローバルメモリとこのエージェントのメモリが、エージェントのユーザー指示に書き込まれます。';

  @override
  String get autoPublishAgentMemory => 'メモリを毎日公開';

  @override
  String get autoPublishAgentMemoryHelp =>
      'ゲートウェイの稼働中に、このファイル内の有効なメモリの要約を毎日更新します。';

  @override
  String get agentMemoryDigestEmpty => '公開できる有効なグローバルメモリまたはエージェントメモリはありません。';

  @override
  String get projectMemory => 'プロジェクトのメモリ';

  @override
  String get publishMemory => '概要を公開';

  @override
  String get projectMemoryHelp =>
      '概要がプロジェクトの指示ファイルに書き込まれます。ファイルにアクセスできる人は誰でも読めます。';

  @override
  String get projectMemoryEmpty => 'このプロジェクトには公開できる有効なメモリがありません。';

  @override
  String get searchMemories => 'メモリを検索';

  @override
  String get unreadableMemories => '読み取れないメモリファイル';

  @override
  String get noMemoriesFound => '該当するメモリがありません';

  @override
  String get addMemory => 'メモリを追加';

  @override
  String get editMemory => 'メモリを編集';

  @override
  String get memoryScope => '適用範囲';

  @override
  String get memoryTags => 'タグ（1 行に 1 つ）';

  @override
  String get memoryWhy => '理由（任意）';

  @override
  String get memoryKindLabel => '種類';

  @override
  String get memoryStateLabel => '状態';

  @override
  String get pinMemory => 'メモリを固定';

  @override
  String memoryKind(String value) {
    String _temp0 = intl.Intl.selectLogic(value, {
      'profile': 'プロフィール',
      'preference': '設定の好み',
      'rule': 'ルール',
      'reference': '参照',
      'fact': '事実',
      'procedure': '手順',
      'episode': '出来事',
      'other': '種類',
    });
    return '$_temp0';
  }

  @override
  String memoryState(String value) {
    String _temp0 = intl.Intl.selectLogic(value, {
      'active': '有効',
      'candidate': '確認待ち',
      'archived': 'アーカイブ済み',
      'superseded': '置き換え済み',
      'other': 'すべての状態',
    });
    return '$_temp0';
  }

  @override
  String get projectInstructions => 'プロジェクトの指示';

  @override
  String get projectFolder => 'プロジェクトフォルダー';

  @override
  String get openProject => 'プロジェクトを開く';

  @override
  String get restoreInstructions => '前のバージョンを復元';

  @override
  String get relayFallback => '直接接続失敗時のリレー回線アドレス（任意）';

  @override
  String get listView => 'リスト表示';

  @override
  String get gridView => 'グリッド表示';

  @override
  String get gatewayProtocol => 'ゲートウェイのプロトコル';

  @override
  String get nativeModelProtocol => '各モデルのネイティブプロトコルを使う';

  @override
  String get roleModels => '役割別のモデル';

  @override
  String get roleModelId => 'モデル ID';

  @override
  String get resetRole => '役割をリセット';

  @override
  String get syncModelCatalog => 'モデル一覧を同期';

  @override
  String get thinkingLevels => '思考レベル';

  @override
  String get sessionThinking => 'セッションの思考レベル';

  @override
  String get thinkingAuto => '自動';

  @override
  String get thinkingMinimal => '最小';

  @override
  String get thinkingLow => '低';

  @override
  String get thinkingMedium => '中';

  @override
  String get thinkingHigh => '高';

  @override
  String get thinkingExtraHigh => '非常に高い';

  @override
  String get thinkingMax => '最大';

  @override
  String get ompProfile => 'Oh My Pi プロファイル';

  @override
  String get advisorSettings => 'アドバイザー設定';

  @override
  String get advisorReview => 'レビューのタイミング';

  @override
  String get advisorWait => '待機を開始する未完了レビュー数';

  @override
  String get advisorWake => '実行再開に必要な指摘の重要度';

  @override
  String get inheritSetting => '既定値を使用';

  @override
  String get everyTurn => '毎ターン';

  @override
  String get runEnd => '実行終了時';

  @override
  String get allReviews => 'すべてのレビューを待つ';

  @override
  String get minorNote => '軽微な指摘';

  @override
  String get concernNote => '懸念事項';

  @override
  String get blockerNote => '進行を妨げる問題';

  @override
  String get memberPatterns => 'モデルのパターン（1 行に 1 つ）';

  @override
  String get automaticDistillation => '記憶の自動抽出';

  @override
  String get automaticDistillationHelp =>
      'ゲートウェイの稼働中、Crabforge は非アクティブなセッションのユーザーメッセージを選択したモデルルートに送信します。抽出された候補は記憶ライブラリで確認できます。';

  @override
  String get distillationEnabled => '有効';

  @override
  String get distillationLookback => 'さかのぼる日数';

  @override
  String get allSessions => '一覧の全セッション';

  @override
  String get distillationRun => '今すぐ読み込む';

  @override
  String get pluginBundles => '共有プラグインライブラリ';

  @override
  String get piProjectPackages => 'Pi のプロジェクトパッケージ';

  @override
  String get claudeProjectPackages => 'Claude Code のプロジェクトプラグイン';

  @override
  String get codexProjectPackages => 'Codex のプロジェクトプラグイン';

  @override
  String get antigravityProjectPackages => 'Antigravity のプロジェクトプラグイン';

  @override
  String get workspacePluginConfirm =>
      '信頼済みのこのプロジェクトを開くと、クライアントが確認済みのプラグインのコードを実行することがあります。';

  @override
  String get claudePackageConfirm =>
      'Claude Code が確認済みのプラグインをこのプロジェクトにインストールします。プロジェクトを開くと、プラグインのフックが実行されることがあります。';

  @override
  String get piPackageConfirm => '信頼済みのプロジェクトを開くと、Pi がパッケージの拡張機能を実行できます。';

  @override
  String get piExportAssignments => '割り当てをエクスポート';

  @override
  String get piApplyAssignments => '割り当てを適用';

  @override
  String get piAssignmentsTooLarge => '割り当てファイルが 1 MiB を超えています。';

  @override
  String piPackageStatus(String status) {
    String _temp0 = intl.Intl.selectLogic(status, {
      'available': '割り当て可能',
      'applied': '割り当て済み',
      'pending': '同期可能',
      'detached': 'ライブラリから削除済み',
      'conflict': '既存の項目を保持',
      'other': '',
    });
    return '$_temp0';
  }

  @override
  String get importPluginBundle => 'プラグインバンドルをインポート';

  @override
  String get previewPluginBundle => 'バンドルのプレビュー';

  @override
  String get pluginBundleSource => 'フォルダー、マニフェスト、または Git URL';

  @override
  String get noPluginBundles => '保存されたプラグインバンドルはありません。';

  @override
  String get otherPluginEntries => 'その他のマニフェスト項目';

  @override
  String get noBundleResources => 'このファイルにリソースはありません。';

  @override
  String get copyBundleResource => 'ライブラリにコピー';

  @override
  String get bundleResourceCopied => 'ライブラリにコピー済み';

  @override
  String get openPluginArchive => 'TAR アーカイブを開く';

  @override
  String get exportPluginArchive => 'プラグインアーカイブをエクスポート';

  @override
  String get pluginArchiveSaved => 'プラグインアーカイブを保存しました';

  @override
  String get pluginCatalog => 'プラグインを探す';

  @override
  String get noAvailablePlugins => 'これらのマーケットプレイスに利用可能なプラグインはありません。';

  @override
  String get exportPluginSettings => 'プラグイン設定をエクスポート';

  @override
  String get importPluginSettings => 'プラグイン設定をインポート';

  @override
  String get claudePlugins => 'Claude Code プラグイン';

  @override
  String get pluginMarketplaces => 'マーケットプレイス';

  @override
  String get addPluginMarketplace => 'マーケットプレイスを追加';

  @override
  String get pluginSource => 'マーケットプレイスのパスまたは URL';

  @override
  String get installPlugin => 'プラグインをインストール';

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
  String get nativePluginTrust =>
      'This executable will run with your user permissions. Verify the publisher before installing.';

  @override
  String get updatePlugin => 'プラグインを更新';

  @override
  String get enablePlugin => 'プラグインを有効化';

  @override
  String get disablePlugin => 'プラグインを無効化';

  @override
  String get pluginEnabled => '有効';

  @override
  String get noClaudePlugins => 'このスコープには Claude Code プラグインがインストールされていません。';

  @override
  String get shareGroup => '共有用にグループをコピー';

  @override
  String get groupCopied => 'グループをクリップボードにコピーしました';

  @override
  String get importGroup => 'グループをインポート';

  @override
  String get sharedGroupText => '共有されたグループのテキスト';

  @override
  String get replaceGroup => '同じ ID の既存グループを置き換える';

  @override
  String get missingMembers => '利用できないメンバー';

  @override
  String get replacedMembers => '置き換えたメンバー';

  @override
  String routeSession(String id) {
    return 'セッション $id';
  }

  @override
  String get enableGroup => 'グループを有効にする';

  @override
  String get disableGroup => 'グループを無効にする';

  @override
  String get listGroupModels => 'クライアントのモデル一覧にグループ内のモデルを表示';

  @override
  String get copyGroup => 'グループを複製';

  @override
  String get groupNote => 'グループのメモ（任意）';

  @override
  String get firstContentSeconds => '最初のコンテンツの待機時間（秒）';

  @override
  String get groupFirstContentHelp => '0 は上位の設定を引き継ぎ、-1 はメンバーの応答を待ちます。';

  @override
  String get defaultFirstContentHelp =>
      'ルーティンググループの既定値です。0 または -1 は各メンバーの応答を待ちます。';

  @override
  String get invalidFirstContent => '-1 から 2147483647 までの整数を入力してください。';

  @override
  String get groupPatienceSeconds => '再試行の制限時間（秒）';

  @override
  String get groupPatienceHelp => '0 で設定を継承し、-1 で再試行を無効にします。';

  @override
  String get groupRoutingRules => 'ルーティングルール（JSON）';

  @override
  String get invalidGroupRoutingRules =>
      'ルールの JSON 配列、または rules 配列を持つ JSON オブジェクトを入力してください。';

  @override
  String get classifyTimeoutSeconds => '分類器のタイムアウト（秒）';

  @override
  String get classifyTimeoutHelp => '1〜60 秒を指定します。0 では既定の 15 秒が適用されます。';

  @override
  String get defaultGroupPatienceHelp => '0 は 60 秒、-1 は再試行を無効にします。';

  @override
  String get invalidGroupPatience => '-1 から 240 までの整数を入力してください。';

  @override
  String get enableMember => 'メンバーを有効にする';

  @override
  String get disableMember => 'メンバーを無効にする';

  @override
  String get manualRouting => '手動選択';

  @override
  String get selectMember => 'このメンバーを選択';

  @override
  String get providerCatalogs => 'models.dev カタログ ID（任意）';

  @override
  String get anthropicAuthHeader => 'Anthropic API キーのヘッダー';

  @override
  String get automaticAuthHeader => '自動選択';

  @override
  String get autoGroups => '複数のプロバイダーの同じモデルをまとめる';

  @override
  String get restoreGroup => 'グループを復元';

  @override
  String get vertexProject => 'Vertex AI プロジェクトの設定';

  @override
  String get cloudProjectId => 'Google Cloud プロジェクト ID';

  @override
  String get vertexLocation => 'Vertex AI のロケーション';

  @override
  String get googleCredentials => 'ADC ファイル（任意）';

  @override
  String get impersonateAccount => '権限を借用するサービス アカウント（任意）';

  @override
  String get models => 'モデル';

  @override
  String get modelCopied => 'モデル ID をコピーしました';

  @override
  String get noModelsFound => '一致するモデルがありません';

  @override
  String get routingStrategy => 'ルーティング方式';

  @override
  String get listedOrder => 'リスト順';

  @override
  String get weightedOrder => '重み付きラウンドロビン';

  @override
  String get memberWeight => 'メンバーの重み';

  @override
  String get invalidWeight => '1 から 1000 までの整数を入力してください。';

  @override
  String get providers => 'プロバイダー';

  @override
  String get routes => 'ルート';

  @override
  String get groups => 'ルートグループ';

  @override
  String get gateway => 'ゲートウェイ';

  @override
  String get language => '言語';

  @override
  String get systemLanguage => 'システムの言語';

  @override
  String confirmRemove(String value) {
    return '$value を削除しますか？';
  }

  @override
  String get cancel => 'キャンセル';

  @override
  String get remove => '削除';

  @override
  String get save => '保存';

  @override
  String get webLogin => 'ウェブログイン';

  @override
  String get antigravityPlugin => 'Antigravity plugin';

  @override
  String get webSignOut => 'ログアウト';

  @override
  String get webSwitchAccount => 'アカウントを切り替え';

  @override
  String get loginHelp => 'Chrome でログインしてから、ここでログインを確認してください。';

  @override
  String get doubaoLoginHelp =>
      'Chrome で Doubao にログインしてから、ここで確認してください。Chrome のセッションはバックグラウンドで維持されます。';

  @override
  String get doubaoLoginVerified =>
      'Doubao のログインを確認しました。Chrome のセッションはバックグラウンドで動作しています。';

  @override
  String get closeLogin => 'ログインを確認';

  @override
  String get webLoginVerified => 'ウェブログインを確認しました';

  @override
  String webLoginCatalogWarning(String reason) {
    return 'ログインを確認しました。モデル一覧を更新できませんでした：$reason';
  }

  @override
  String get chatgptSubscription => 'ChatGPT subscription · Codex';

  @override
  String get chatgptSubscriptionHelp =>
      'Connect an eligible ChatGPT account through the official Codex CLI.';

  @override
  String get chatgptConnect => 'Connect ChatGPT';

  @override
  String get chatgptConnected =>
      'Signed in. Account models are available in Models.';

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
  String get antigravitySubscription => 'Google Antigravity subscription';

  @override
  String get antigravitySubscriptionHelp =>
      'Connect a Google account through the official Antigravity CLI (agy 1.5.17 or later).';

  @override
  String get antigravityConnect => 'Sign in with Google';

  @override
  String get antigravityBrowserHelp =>
      'Finish signing in on Google’s website. Crabforge will detect when you finish.';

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
  String get duplicateGroup => 'このグループ ID は既に使われています。';

  @override
  String get addProvider => 'プロバイダーを追加';

  @override
  String get newGroup => '新規グループ';

  @override
  String get stopToEdit => '設定を編集するにはゲートウェイを停止してください。';

  @override
  String get reload => '再読み込み';

  @override
  String get reloadConfig => '設定を再読み込み';

  @override
  String providerCount(int count) {
    return 'プロバイダー数：$count';
  }

  @override
  String presetCount(int count) {
    return '$count 件の API プリセットから選ぶか、ベース URL を入力してください。';
  }

  @override
  String get providerHelp => '接続先の URL とモデル ID を追加すると、クライアントから利用できます。';

  @override
  String get removeProvider => 'プロバイダーを削除';

  @override
  String get webProviders => 'ブラウザープロキシ';

  @override
  String get webHelp =>
      'Chrome と対応する ChromeDriver をインストールしてください。サイトを追加してログインを確認し、ゲートウェイからベース URL とキーをコピーします。';

  @override
  String get webPendingAuthorization =>
      'Doubao、Qwen、Tencent Yuanbao のウェブ版を連携するには、各提供元の許可が必要です。';

  @override
  String get doubaoBrand => 'Doubao';

  @override
  String get qwenBrand => 'Qwen';

  @override
  String get yuanbaoBrand => 'Tencent Yuanbao';

  @override
  String openOfficialWebSite(String site) {
    return '$site のウェブサイトを開く';
  }

  @override
  String get webApiBase => 'ブラウザープロキシのベース URL';

  @override
  String get copyWebApiBase => 'ブラウザープロキシのベース URL をコピー';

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
    return '$value ウェブ版';
  }

  @override
  String get groupNeedsProvider => 'ルートグループを作成する前にプロバイダーとモデルを追加してください。';

  @override
  String get groupHelp => '優先順に追加します。レート制限やサーバー障害が発生すると次のメンバーを試します。';

  @override
  String get removeGroup => 'グループを削除';

  @override
  String recentAttempts(int count) {
    return '最近の接続試行：$count 件';
  }

  @override
  String get historyLimit => '現在のプロセスの直近 128 件';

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
  String get waiting => 'クライアントのリクエストを待っています。';

  @override
  String get historyHelp => 'ゲートウェイを起動するとルート履歴が表示されます。';

  @override
  String get running => 'ゲートウェイ稼働中';

  @override
  String get stopped => 'ゲートウェイ停止中';

  @override
  String get stop => 'ゲートウェイを停止';

  @override
  String get start => 'ゲートウェイを起動';

  @override
  String get keyCopied => 'ゲートウェイキーをコピーしました';

  @override
  String get copyKey => 'クライアントキーをコピー';

  @override
  String get networkSettings => 'ネットワーク設定';

  @override
  String get browserOrigins => '許可するブラウザーのオリジン（1 行につき 1 件）';

  @override
  String get localPeer => 'ローカルのピア ID';

  @override
  String get copyPeer => 'ピア ID をコピー';

  @override
  String get peerCopied => 'ピア ID をコピーしました';

  @override
  String get listenAddress => '待受アドレス';

  @override
  String get disabled => '無効';

  @override
  String get trustedPeers => '信頼するピア';

  @override
  String get clients => 'クライアント接続';

  @override
  String get clientPicker => 'クライアント';

  @override
  String get clientAddressPending => 'ゲートウェイを起動すると、このクライアントのアドレスが表示されます。';

  @override
  String get clientSettings => 'クライアント設定';

  @override
  String get clientResources => 'ローカルリソース';

  @override
  String get supportedClients => 'クライアント一覧';

  @override
  String get noProviderModels => 'モデルが設定されていません';

  @override
  String get noMatchingAttempts => '検索条件に一致するリクエストはありません。';

  @override
  String get agentRoot => 'エージェントの API ルート URL';

  @override
  String get copyRoot => 'ルート URL をコピー';

  @override
  String get rootCopied => 'ルート URL をコピーしました';

  @override
  String get agentHelp =>
      'Chat Completions と Responses では末尾に /v1 を追加します。ルート履歴には選択したエージェントが表示されます。';

  @override
  String get tunnel => 'リモートゲートウェイのトンネル';

  @override
  String get disconnected => '未接続';

  @override
  String get connect => '接続';

  @override
  String get disconnect => '切断';

  @override
  String get apiBase => 'API ベース URL';

  @override
  String get copyBase => 'ベース URL をコピー';

  @override
  String get baseCopied => 'API ベース URL をコピーしました';

  @override
  String get changed => '設定が変更されました。モデルを再取得してください。';

  @override
  String get catalogRefreshInterval => 'モデル一覧の更新間隔';

  @override
  String get catalogAutoInclude => 'ルールに一致するモデルを自動で追加';

  @override
  String modelsRead(int count) {
    return 'モデルを $count 件取得しました。保存前に編集できます。';
  }

  @override
  String get presetLoaded => 'プリセットのモデルを読み込みました。アカウントに合わせて編集できます。';

  @override
  String get editProvider => 'プロバイダーを編集';

  @override
  String get searchPresets => '名前でプリセットを検索';

  @override
  String get providerId => 'プロバイダー ID';

  @override
  String get renameProvider => 'プロバイダー名を変更';

  @override
  String get keyEnv => 'API キーの環境変数';

  @override
  String get keyHint => 'ローカルサービスや AWS IAM を使う Bedrock では省略可';

  @override
  String get resourceRoot => 'リソースのルート URL';

  @override
  String get modelIds => '接続先のモデル ID（1 行に 1 件）';

  @override
  String get providerFallback => '予備のモデルまたはグループ（優先順に 1 行に 1 件）';

  @override
  String get allowProviderFallback => '他のプロバイダーからの代替リクエストを受け付ける';

  @override
  String protocolBase(String value) {
    return '$value のベース URL';
  }

  @override
  String get catalogUrl => 'モデルカタログの URL（任意）';

  @override
  String get catalogHint => '空欄の場合は既定のカタログを使用';

  @override
  String get readingModels => 'モデルを読み込み中';

  @override
  String get readModels => 'モデルカタログを取得';

  @override
  String get requiredField => 'この項目は必須です。';

  @override
  String get createGroup => 'ルートグループを作成';

  @override
  String get editGroup => 'ルートグループを編集';

  @override
  String get groupId => 'ルートグループ ID';

  @override
  String get raisePriority => '優先度を上げる';

  @override
  String get removeMember => 'メンバーを削除';

  @override
  String get addCandidate => '候補モデルを追加';

  @override
  String get connectRemote => 'リモートゲートウェイに接続';

  @override
  String get remoteQuic => 'リモート QUIC アドレス（/p2p/PeerID を含む）';

  @override
  String get localTunnel => 'トンネルのローカル待受アドレス';

  @override
  String get tunnelHelp => 'リモート側でこのピア ID を許可してください。ローカルトンネルにはリモートのキーを使用します。';

  @override
  String get loopback => 'HTTP ループバックアドレス';

  @override
  String get peerListen => 'P2P 待受アドレス（空欄で無効）';

  @override
  String get allowedPeers => '許可するピア ID（1 行に 1 件）';

  @override
  String get rotateMembers => '最初のメンバーを順に切り替える';
}
