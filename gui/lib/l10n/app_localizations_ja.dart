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
  String get registerSubscriptionPlugin => 'サブスクリプションプラグインを登録';

  @override
  String get connectCopilot => 'GitHub Copilot に接続';

  @override
  String get copilotAdapterFile => 'Crabforge の Copilot アダプターを選択';

  @override
  String get copilotRuntimeFile => 'Copilot 公式ランタイムの実行ファイルを選択';

  @override
  String get subscriptionPluginTrust => '信頼できるローカルの実行ファイルだけを登録してください。';

  @override
  String get subscriptionPluginBrowser => 'ブラウザでログインを完了してください。';

  @override
  String get subscriptionQuotaUnknown => '残りの利用枠を取得できません';

  @override
  String get subscriptionAccountUnavailable => 'アカウントの状態を取得できません';

  @override
  String get providerAdvanced => '詳細設定';

  @override
  String get providerProtocol => 'API プロトコル';

  @override
  String get providerApiKey => 'API キー（任意）';

  @override
  String get invalidProviderApiKey =>
      '空白を除く表示可能な ASCII 文字を 4096 文字以内で入力してください。';

  @override
  String get customProvider => 'カスタムプロバイダー';

  @override
  String get providerApiKeyHelp =>
      'Crabforge のローカルデータフォルダーに保存します。空欄にすると現在のキーを保持します。';

  @override
  String get quickClientSetup => 'クライアントのクイック設定';

  @override
  String get quickClientSetupHelp =>
      '検出されたクライアントを選択すると、おすすめのプロバイダーを確認して、このゲートウェイに接続できます。';

  @override
  String get clientCliReady => 'CLI を検出しました';

  @override
  String get clientAppReady => 'デスクトップアプリを検出しました';

  @override
  String get clientProfileFound => 'ローカルプロファイルが見つかりました';

  @override
  String get clientNotDetected => 'CLI が見つかりません';

  @override
  String get clientInstallGuide => 'インストールガイド';

  @override
  String configureProvider(String name) {
    return '$name を設定';
  }

  @override
  String get copyLaunchCommand => '起動コマンドをコピー';

  @override
  String get clientLaunchHelp => 'ゲートウェイを起動し、プロジェクト内でコピーしたコマンドを実行してください。';

  @override
  String get clientFixedPort =>
      'クライアントの設定や起動コマンドのコピーには、ゲートウェイ設定で固定の待受ポートを指定してください。';

  @override
  String get configureClient => 'クライアント設定を書き込む';

  @override
  String get configureClientHelp =>
      'ゲートウェイのアドレスとモデル一覧をクライアント設定に追加します。既定の場所を使うか、既存のファイルを選択します。';

  @override
  String get chooseClientConfig => 'ファイルを選択';

  @override
  String get openCodeConfigured =>
      'OpenCode で /reload を実行し、/connect でゲートウェイキーを入力してから /models で Crabforge のモデルを選択してください。';

  @override
  String get harnessConfigured =>
      'ゲートウェイキーを settings.yaml では CRABFORGE_API_KEY に、Cordis パッチでは CRABFORGE_GATEWAY_KEY に設定し、DeepSeek Harness を開き直してください。';

  @override
  String get shellClientConfigured =>
      'ターミナルでコピーしたコマンドを実行すると、ゲートウェイキーを使ってこの設定を開けます。';

  @override
  String get clientCommandCopied => '起動コマンドをコピーしました';

  @override
  String get clientConnectionSettings => '接続設定';

  @override
  String get harnessSetupHelp =>
      'DeepSeek Harness で「設定」→「モデル」を開き、カスタムプロバイダーを追加します。以下のプロバイダー ID、ベース URL、プロトコル、モデル ID を入力し、Crabforge のクライアントキーを貼り付けてください。';

  @override
  String get workBuddySetupHelp =>
      'WorkBuddy で「設定」→「モデル」→「モデルの追加」から「カスタム」を選択します。詳細設定でカスタムプロトコルを有効にし、エンドポイント、正確なモデル ID、Crabforge のクライアントキーを貼り付けます。エージェントを使う場合はツール呼び出しも有効にしてください。';

  @override
  String get harnessGatewayHelp => 'ゲートウェイを起動するとクライアントキーをコピーできます。';

  @override
  String get accountUsage => 'アカウントと残高';

  @override
  String get agyUsageHelp =>
      'Antigravity CLI にログイン後、/usage でモデルの利用枠とリセット時刻を、/credits で AI クレジットの残高を確認できます。';

  @override
  String get agyOpenCli => 'Antigravity CLI を開く';

  @override
  String get agyManualSignIn => '認証コードでログイン';

  @override
  String get agyAuthorizationHelp =>
      'CLI からブラウザーを開けない場合は、表示された Google の URL を開き、認証コードを CLI に入力してください。ログインできるアカウントと地域は Google が決定します。';

  @override
  String get agySignInRequired =>
      'Antigravity CLI を開いてログインしてから、ここで使用量を更新してください。';

  @override
  String get agyLaunchFailed =>
      'Antigravity CLI を開けませんでした。ターミナルと Antigravity の設定を確認してください。';

  @override
  String get agySharedGateway =>
      'Antigravity CLI はデスクトップ版のゲートウェイを使用しています。Google アカウントを使用するには、このゲートウェイを無効にするか、管理者にお問い合わせください。Crabforge のモデルは引き続き直接起動できます。';

  @override
  String get usageRefresh => '使用量を更新';

  @override
  String get usageApiBlocked => 'プロバイダーから API リクエストの残高不足が報告されました。';

  @override
  String get usageApiBalance => 'API 残高';

  @override
  String get extensions => '拡張機能';

  @override
  String get privacyGuard => 'Rust 製プライバシーフック';

  @override
  String get privacyGuardHelp =>
      'プロンプトで検出した機密情報とメールアドレスをブロックします。クライアントの PATH に crabforge-cli が必要です。';

  @override
  String get requestRedaction => '送信リクエストの機密情報をマスク';

  @override
  String get requestRedactionHelp =>
      '転送前に JSON 内の一般的な API キー、Bearer トークン、秘密鍵、メールアドレスをマスクします。有効時はマルチパートアップロードを無効にします。';

  @override
  String get requestRedactionRunning => 'マスク設定を変更するにはゲートウェイを停止してください。';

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
  String get memorySync => 'メモリを同期';

  @override
  String get backupBucket => 'S3 バケットとフォルダー';

  @override
  String get backupAzureContainer => 'Azure アカウント、コンテナー、フォルダー';

  @override
  String get backupAzureEndpoint => 'Blob エンドポイント URL（任意）';

  @override
  String get backupAzureCredential => 'コンテナーの SAS URL、SAS トークン、またはアカウントキー';

  @override
  String get backupEndpoint => 'エンドポイント URL（AWS では省略可）';

  @override
  String get backupRegion => '署名リージョン（省略可）';

  @override
  String get backupPathStyle => 'URL のパスにバケット名を含める';

  @override
  String get backupAccessKey => 'アクセスキー ID';

  @override
  String get backupSecretKey => 'シークレットアクセスキー';

  @override
  String get backupRepository => 'GitHub の非公開リポジトリとフォルダー';

  @override
  String get backupBranch => 'ブランチ（省略可）';

  @override
  String get backupToken => 'Contents の読み書き権限を持つトークン';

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
  String get syncSaved => '保存済みの同期先';

  @override
  String get syncSave => 'この同期先を保存';

  @override
  String get syncReplace => '保存済みの同期先を置き換える';

  @override
  String get syncSaveHelp =>
      '同期を適用すると、認証情報がこのデバイスに保存されます。定期同期はゲートウェイの実行中に行われます。';

  @override
  String get syncInterval => '同期間隔';

  @override
  String get syncManual => '手動のみ';

  @override
  String get syncNow => '今すぐ同期';

  @override
  String get syncForget => '同期先を削除';

  @override
  String get syncFailed => '前回の同期に失敗しました。';

  @override
  String get syncLast => '前回の同期成功日時';

  @override
  String get syncNext => '次回の試行';

  @override
  String get syncRetryAfter => '再試行できる日時';

  @override
  String get syncUnavailable =>
      '保存した認証情報を読み込めません。今回のみ同期するか、同期先を削除してから保存し直してください。';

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
  String get syncHooks => 'フックの定義を同期';

  @override
  String get syncHooksHelp =>
      'コマンド、イベント、マッチ条件、タイムアウトを同期します。クライアントとプロジェクトへの割り当てはこの端末にのみ保存されます。ダウンロードしたコマンドを確認してから割り当ててください。';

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
  String get syncEnvironment => '変数名を同期';

  @override
  String get syncEnvironmentHelp =>
      '共有するのは名前だけです。値とクライアントへの割り当てはこの端末に保存されます。ダウンロードした変数は、この端末で値を入力してから割り当ててください。';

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
  String get skillGroups => 'スキルグループ';

  @override
  String get editSkillGroup => 'スキルグループを編集';

  @override
  String get skillGroupHelp =>
      '選択したスキルは以前のグループからこのグループに移動します。クライアントへの割り当ては変わりません。';

  @override
  String get ungroupSkills => 'グループを解除';

  @override
  String get ungroupedSkills => '未分類';

  @override
  String get noMatchingSkills => '一致するスキルがありません';

  @override
  String get skillGroupsSkipped =>
      'グループの変更をスキップしました。すべてのスキルが利用可能か確認し、新規または互換性のないグループを見直してください。';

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
  String get mcpOAuthClient => 'OAuth 公開クライアント ID（任意）';

  @override
  String get mcpAccountLabel => 'アカウント名';

  @override
  String get mcpAddAccount => 'アカウントを追加';

  @override
  String get mcpExpired => '再度ログインしてアクセスを回復してください';

  @override
  String get mcpOAuthHelp =>
      'ブラウザでログインします。ログイン中は、このデバイスのゲートウェイ所有者のみがこのサーバーを使用できます。ID を空欄にすると自動登録されます。';

  @override
  String get assignMcpServer => 'このプロジェクトに割り当てる';

  @override
  String get unassignMcpServer => 'このプロジェクトへの割り当てを解除';

  @override
  String get syncMcpLibrary => '割り当てを同期';

  @override
  String get syncMcpDefinitions => 'サーバー定義を同期';

  @override
  String get syncCommands => 'スラッシュコマンドを同期';

  @override
  String get syncSubagents => 'サブエージェントを同期';

  @override
  String get syncResourcesHelp =>
      'ユーザーライブラリの定義を同期します。ダウンロードしたプロンプトは内容を確認してからクライアントやプロジェクトに割り当ててください。プレビューにはサイズと短いフィンガープリントが表示されます。';

  @override
  String get syncResourcesSkipped => '使用中、機密情報を含む、互換性がない、または確認待ちの定義をスキップしました';

  @override
  String get syncMcpDefinitionsHelp =>
      '暗号化されたバックアップのサーバー定義を確認します。ダウンロードしたサーバーは初期状態で無効です。ログイン情報とプロジェクトへの割り当てはこの端末に残ります。認証情報には環境変数への参照を使用してください。';

  @override
  String get syncMcpDefinitionsSkipped => 'ローカル設定や認証情報を保護するためにスキップしたサーバー';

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
  String get mcpShared => 'MCP ルーターが有効な場合に使用';

  @override
  String get mcpOnDemand => '検索機能のないクライアントでツールが 10 個を超えたら必要時に読み込む';

  @override
  String get mcpSessionAgents =>
      'ローカルの MCP クライアントに、選択したエージェントの会話とツール出力の検索と閲覧を許可する';

  @override
  String get mcpKeepAlive => 'アイドル時もサーバーを実行';

  @override
  String get mcpIdle => 'アイドルタイムアウト（秒）';

  @override
  String get mcpDisabledTools => '無効にするツール（カンマ区切り）';

  @override
  String get addRule => 'ルールを追加';

  @override
  String get editRule => 'ルールを編集';

  @override
  String get syncRules => 'ルールを適用';

  @override
  String get syncRuleDefinitions => 'ルールを同期';

  @override
  String get syncSkills => 'スキルを同期';

  @override
  String get syncPlugins => 'プラグインバンドルを同期';

  @override
  String get syncPluginsHelp =>
      '暗号化バックアップ内のプラグインフォルダを丸ごとマージします。プロジェクトに割り当てる前に、ダウンロードしたファイルを確認してください。取得元、インストール状態、プロジェクトへの割り当てはこの端末にのみ保存されます。';

  @override
  String get syncSkillsHelp =>
      'グループ、SKILL.md とスクリプトを含む関連ファイルを同期します。元のパスとクライアントへの割り当てはこの端末にのみ保存されます。ダウンロードしたファイルを確認してからスキルを割り当ててください。';

  @override
  String get syncRuleDefinitionsHelp =>
      'Markdown とファイルパターンを同期します。ダウンロードしたルールは未割り当てです。本文と適用範囲を確認してからクライアントを選択してください。パターンのないルールはすべての会話に適用されます。';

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
  String get instructionSets => '指示セット';

  @override
  String get linkInstructions => 'Markdown ファイルをリンク';

  @override
  String get linkedInstructionsHelp =>
      '公開時に最新の内容を読み込みます。リンクしたセットはこの端末にのみ保存されます。本文は元のファイルで編集してください。';

  @override
  String get followInstructions => 'リンクしたファイルの変更時にこのクライアントを更新';

  @override
  String get stopFollowingInstructions => 'ファイルの自動更新を停止';

  @override
  String get instructionSetIdHelp =>
      '128 文字以内で一意の ID を入力してください。先頭は半角英数字で、以降はピリオド、ハイフン、アンダースコアも使えます。';

  @override
  String get addInstructionSet => '指示セットを作成';

  @override
  String get editInstructionSet => '指示セットを編集';

  @override
  String get instructionSetHelp =>
      '有効なセットを選択したクライアントごとに順番に結合します。このクライアントの管理対象の指示を置き換える前にプレビューを確認してください。';

  @override
  String get instructionExtra => 'クライアント固有の追加指示';

  @override
  String get publishInstructions => '指示を公開';

  @override
  String get noInstructions => 'このクライアントには指示が選択されていません';

  @override
  String get syncInstructions => '指示セットを同期';

  @override
  String get syncInstructionsHelp =>
      '名前と Markdown を同期します。ダウンロードしたセットは初期状態では無効です。割り当て、追加指示、公開はこのデバイスに限られます。';

  @override
  String get moveEarlier => '上へ移動';

  @override
  String get moveLater => '下へ移動';

  @override
  String get antigravitySharedInstructions =>
      'Antigravity と agy はこのファイルを共有します。ここにメモリを公開すると、両方のクライアントがグローバルメモと agy 用のメモを読めるようになります。';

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
  String get mcpVision => 'MCP 画像認識';

  @override
  String get mcpGeneration => 'MCP 画像・動画生成';

  @override
  String get mcpImageModel => '画像生成モデル';

  @override
  String get mcpVideo => '動画生成を許可';

  @override
  String get mcpVideoModel => '動画生成モデル';

  @override
  String get mcpWebSearch => 'ウェブ検索とページの読み取り';

  @override
  String get mcpWebSearchHelp =>
      'MCP ルーターがオフでも Codex は検索できます。オンにすると、MCP 経由で両方のツールを利用できます。';

  @override
  String get mcpSearchCount => '既定の検索結果数';

  @override
  String get mcpMergeSearch => '検索結果を統合…';

  @override
  String get mcpFallbackSearch => '予備の検索サービスを追加…';

  @override
  String get searchFallbackHelp =>
      '予備のサービスを順に試します。メインサービスの利用枠や残高が尽きた場合、またはレート制限に達した場合は、予備のサービスがすべて失敗すると、許可された他のプロバイダーを最大 2 社まで試します。';

  @override
  String get searchApiPlan => '追加の検索 API';

  @override
  String get searchApiFirst => '検索 API を先に試す';

  @override
  String get managedSearch => 'チャットでゲートウェイ検索を使用';

  @override
  String get managedSearchHelp =>
      'チャットと Codex のリアルタイムのウェブ検索にこのプランを使用します。固定したアカウントやキャッシュ・インデックス検索では元の経路を使用します。';

  @override
  String get codexWebRunKeep => 'プロファイルの設定を維持';

  @override
  String get codexWebRunLive => 'リアルタイム検索';

  @override
  String get codexWebRunCached => 'キャッシュのみ';

  @override
  String get codexWebRunHelp =>
      '新規プロファイルでは検索が無効です。リアルタイム検索はゲートウェイ経由で実行されます。キャッシュ検索には対応する中継先が必要です。';

  @override
  String get searchApiOrderHelp =>
      '最初の方法が失敗すると、ゲートウェイはもう一方にクエリを送信します。検索が完了して該当する結果がなければ、そこで終了します。';

  @override
  String get mcpOptionalKey => '任意';

  @override
  String get mcpKeySelection => 'API キーの選択方法';

  @override
  String get mcpRotateKeys => 'キーを交代で使用';

  @override
  String get mcpOrderedKeys => 'キーを上から順に使用';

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
  String distillationStarted(String date, String time) {
    return '前回の開始日時 $date $time';
  }

  @override
  String distillationSummary(String attempted, String read, String proposed) {
    return '試行 $attempted 回 · 読み込んだセッション $read 件 · 新しい候補 $proposed 件';
  }

  @override
  String get reviewMemoryCandidates => 'メモリ候補を確認';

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
  String get nativePluginRegistry => 'ネイティブプラグイン一覧';

  @override
  String get nativePluginOpenIndex => 'レジストリファイルを開く';

  @override
  String get nativePluginSearch => 'プラグインを検索';

  @override
  String get nativePluginNoResults => '一致するプラグインはありません';

  @override
  String get nativePluginUnavailable => 'このプラットフォーム用の実行ファイルがありません';

  @override
  String get nativePluginDigest => '配布元が公開した SHA-256';

  @override
  String get nativePluginRuntime => 'ローカルランタイムを選択';

  @override
  String get pluginLocalProfile => '既存の CLI ログインをプラグインで使用することを許可';

  @override
  String get pluginVerifiedBundle => '配布パッケージを検証しました。同梱の SHA-256 を使用します。';

  @override
  String get pluginStandardBilling =>
      'Z.ai または BigModel の標準 API は別途課金されます。Coding Plan のキーは使用できません。';

  @override
  String get pluginFreeModels => 'OpenCode CLI · 無料の Zen チャットモデルのみ';

  @override
  String get nativePluginTrust =>
      'このファイルは現在のユーザー権限で実行されます。インストール前に配布元を確認してください。';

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
  String get deepseekNativeFetch => 'ウェブ検索中に DeepSeek Flash がページを開くことを許可する';

  @override
  String get providerSearches =>
      'このプロバイダーは Messages または Responses でウェブ検索を実行できます';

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
  String get quotaSoonest => '利用枠のリセットが早い順';

  @override
  String get quotaLeastUsed => '使用率が低い順';

  @override
  String get quotaPace => '時間あたりの週間残量が多い順';

  @override
  String get quotaPaceDrain => '期限の近い利用枠をアカウントごとに使い切る';

  @override
  String get routeReceiving => '応答を受信中';

  @override
  String get routeFirstToken => '最初のトークン';

  @override
  String get routeQueued => '待ち時間';

  @override
  String get routeTierAsked => '要求したサービス階層';

  @override
  String get routeTierSent => '送信したサービス階層';

  @override
  String get sentModel => 'プロバイダーに送信したモデル';

  @override
  String get listedModelId => 'カタログのモデル ID';

  @override
  String get modelApi => 'プロバイダー API';

  @override
  String get modelSpeed => 'サービスレベル';

  @override
  String get inheritTier => 'サービスレベルを継承';

  @override
  String get offerFast => 'クライアントで Fast を選択可能にする';

  @override
  String get offerFastHelp =>
      'Fast に対応していてもカタログに記載がない中継サービス向けです。既定のレベルは変わりません。';

  @override
  String get clientSpeeds => 'クライアント別の設定';

  @override
  String get memberSpeeds => 'メンバー別の設定';

  @override
  String get tierUnavailable => 'この API では利用できません';

  @override
  String get listedModelIdHelp =>
      'クライアントとルーティンググループが使う ID です。空欄にするとプロバイダーの元の ID に戻ります。';

  @override
  String get sentModelHelp =>
      '* はカタログのモデル ID を表します。空欄にすると既定値を継承します。Chat、Responses、Messages およびトークン数の計算に適用されます。';

  @override
  String get usageCredits => '消費クレジット';

  @override
  String get usageWebSearches => 'ウェブ検索回数';

  @override
  String get usagePageReads => 'ページ読み取り回数';

  @override
  String get creditRate => 'リクエストあたりのクレジット';

  @override
  String get routeTierServed => '報告されたサービス階層';

  @override
  String get routeUpstreamStop => 'プロバイダーの停止理由';

  @override
  String get routeCheap => '設定単価が低い順';

  @override
  String get keyRoutingFollow => 'グループの設定に従う';

  @override
  String get quotaDrain => '各アカウントの利用枠を順番に使い切る';

  @override
  String get routeFree => '無料モデルを優先し、残りはリスト順';

  @override
  String get routeExpiring => '期限の近い無料枠を優先し、次にリセットの早い順';

  @override
  String get routeFreeCheap => '期限の近い無料枠を優先し、次に低価格順';

  @override
  String get routeSmall => '必要な容量を満たす最小のコンテキスト';

  @override
  String get routeFast => '直近のストリームが速い順';

  @override
  String get accountFirst => 'アカウント一覧の先頭に移動';

  @override
  String get accountCap => '利用枠の使用上限';

  @override
  String get accountExcluded => '除外するモデル ID（1 行に 1 件）';

  @override
  String get accountPool => 'プラグインの全アカウントに適用する設定';

  @override
  String get accountAffinity => 'セッションとアカウントの関連付け';

  @override
  String get accountPrefer => '前回のアカウントを優先';

  @override
  String get accountSession => '新規セッションを分散';

  @override
  String get accountStrict => '同じアカウントを使用し、使えない場合はエラー';

  @override
  String get reportedTokens => '報告されたトークン数';

  @override
  String get modelProfiles => 'クライアントのモデルプロファイル';

  @override
  String get syncProfiles => 'モデルプロファイルを同期';

  @override
  String get syncProviders => 'プロバイダーを同期';

  @override
  String get syncProvidersHelp =>
      'HTTPS API の接続先とモデルカタログを同期します。追加されたプロバイダーは初期状態で無効です。キーとログイン情報はこの端末に残ります。他の端末での接続先の変更や削除は反映されません。';

  @override
  String get syncProvidersSkipped => 'この端末専用、互換性がない、または片方で削除されたプロバイダーをスキップしました';

  @override
  String get syncSettings => 'ゲートウェイ設定を同期';

  @override
  String get syncAgents => '現在のモデルを同期';

  @override
  String get syncAgentsHelp =>
      '接続済みクライアントで選択したモデルと対応する推論レベルを同期します。適用前に変更を確認してください。アカウントと保存済みモデルリストは個別に管理されます。';

  @override
  String get syncAgentsSkipped => '選択内容が非公開または利用できないクライアントをスキップしました';

  @override
  String get syncAgentFiles => 'クライアント設定を同期';

  @override
  String get syncAgentFilesHelp =>
      'Claude Code、Codex、Pi の既存の設定から対応する項目を統合します。権限とサンドボックスの変更は適用前に確認してください。定期同期ではこれらの変更をスキップします。アカウントとモデルは端末に残ります。';

  @override
  String get syncAgentFilesSkipped => 'スキップしたファイルと設定';

  @override
  String get geminiGatewayHelp =>
      'このモデルを agent gemini --saved 用に保存します。ゲートウェイは専用の Gemini CLI プロファイルを使用し、Google のログイン設定を保持します。';

  @override
  String get agyGatewayHelp =>
      'このモデルを agent agy --saved 用に保存します。オプションなしで agent agy を実行すると Google アカウントを使用します。Antigravity CLI の設定はこのデバイスに残ります。';

  @override
  String get agySubagent => 'サブエージェントのモデル';

  @override
  String get agyFastTools => 'ワークスペースの一括処理ツール';

  @override
  String get agyFastToolsHelp =>
      '信頼できるプロジェクト向けです。Antigravity CLI とデスクトップ版で、ファイルの検索・読み取り・編集、シェルコマンドの実行、新しいセッションへのプロジェクト概要の追加ができます。変更後に Antigravity を再起動してください。';

  @override
  String get agyRequestedModel => 'agy が要求したモデルを使用';

  @override
  String get agySubagentHelp =>
      'サブエージェント、スウォームのワーカー、メインセッションが組み込みの Gemini モデルを要求したときに、このルートを使います。ルートが利用できない場合やキーに権限がない場合は、元のモデルを使用します。';

  @override
  String get syncSettingsHelp =>
      'ルーティングのタイムアウト、メディアモデル、検索設定を同期します。認証情報、ネットワークアクセス権、プライバシー設定はこのデバイスに保持されます。';

  @override
  String get searchFallbacks => '予備の検索プロバイダーとモデル';

  @override
  String get modelProfileName => 'プロファイル名';

  @override
  String get modelProfileHelp =>
      'クライアントごとにモデルを選びます。対応するクライアントでは先頭のモデルが既定になります。適用すると選択したクライアントの設定ファイルが更新されます。';

  @override
  String get applyModelProfile => 'プロファイルを適用';

  @override
  String get tokenInput => '入力';

  @override
  String get tokenOutput => '出力';

  @override
  String get tokenCache => 'キャッシュ読み取り / 書き込み';

  @override
  String get tokenRates => '100 万トークンあたりの単価（米ドル）';

  @override
  String get modelLimits => 'モデル設定';

  @override
  String get contextWindow => 'コンテキストウィンドウ';

  @override
  String get outputLimit => '最大出力トークン数';

  @override
  String get limitHelp => '128k や 1m などのトークン数を入力します。空欄にすると既定値を継承します。';

  @override
  String get invalidLimit => '1～4,294,967,295 の範囲で入力してください。';

  @override
  String get usageAlias => '使用量集計用の別名';

  @override
  String get usageAliasHelp =>
      '各プロバイダーでこのモデル ID に使用量をまとめます。料金はリクエストごとの単価で計算します。空欄にすると別名を削除します。';

  @override
  String get largestWindow => 'メンバーの最大ウィンドウ';

  @override
  String get smallestWindow => 'メンバーの最小ウィンドウ';

  @override
  String get fixedWindow => 'カスタムウィンドウ';

  @override
  String get compactAt => '自動圧縮のしきい値（トークン）';

  @override
  String get longConversations => '長い会話';

  @override
  String get compactHelp =>
      'モデル、プロバイダー、グループのしきい値が優先されます。共通設定が自動の場合、Grok Build は独自の既定値を使用します。ファイルの更新にはプロファイルを再適用してください。';

  @override
  String get compactPolicy => '自動圧縮ポリシー';

  @override
  String get sharedPolicy => '共通設定';

  @override
  String get compactPercent => '圧縮を開始する使用率（%）';

  @override
  String get percentRange => '1～100 の整数を入力してください。';

  @override
  String get defaultWindow => 'カタログの既定ウィンドウ';

  @override
  String get fullWindow => '利用可能な最大ウィンドウ';

  @override
  String get clientWindows => 'クライアント別のコンテキストウィンドウ';

  @override
  String get clientWindowsHelp =>
      '各クライアントに表示するサイズを設定します。空欄で既定値に戻ります。保存したプロファイルを再適用するとファイルが更新されます。';

  @override
  String get catalogRates => 'カタログ単価';

  @override
  String get otelExport => 'OTLP エクスポート';

  @override
  String get gatewayKeys => 'ゲートウェイキー';

  @override
  String get keyAdd => 'キーを追加';

  @override
  String get keyGroups => 'アカウントグループ';

  @override
  String get keyGroupExport => '暗号化バックアップをエクスポート';

  @override
  String get keyGroupImport => '暗号化バックアップをインポート';

  @override
  String get keyGroupSync => 'アカウントグループを同期';

  @override
  String get keyGroupLocal => 'このデバイスの変更';

  @override
  String get keyGroupRemote => 'リモートストレージの変更';

  @override
  String get keyGroupUnchanged => '変更なし';

  @override
  String routeServedModel(String model) {
    return '応答のモデル $model';
  }

  @override
  String get keyAddGroup => 'アカウントグループを追加';

  @override
  String get keyShareQuotas => 'ローカルでの割り当て照会を許可';

  @override
  String get keyShareMemory => 'MCP 経由で共有メモリの読み書きを許可';

  @override
  String get keyChatOnly => 'チャットモデルのみ一覧に表示';

  @override
  String get shareLan => 'ローカルネットワークで共有';

  @override
  String get keyAdmin => 'ゲートウェイ管理権限';

  @override
  String get keyAdminLocal => 'このコンピューターのみ';

  @override
  String get keyAdminAny => 'このコンピューターと共有ネットワーク';

  @override
  String get keyAdminHelp => '管理者はキーの発行、予算の変更、ルーティンググループとアカウントグループの編集ができます。';

  @override
  String get keyReadOnly => '読み取り専用';

  @override
  String get keyReadOnlyHelp =>
      '使用量、上限、許可されたクォータとリクエスト状況の照会のみに制限します。有効にすると管理権限とキー発行権限が解除されます。';

  @override
  String get keyFollow => 'ゲートウェイの設定を使用';

  @override
  String get keyServiceTier => 'OpenAI サービスティア';

  @override
  String get keyTierFollow => 'リクエストの指定に従う';

  @override
  String get keyTierStandard => '標準';

  @override
  String get keyAliases => 'モデルの別名';

  @override
  String get keyAliasesHelp => 'このキー専用の別名をモデルやグループに設定します。権限と予算は元の対象に適用されます。';

  @override
  String get keyAliasAdd => '別名を付けるモデルまたはグループを選択';

  @override
  String get keyAliasName => 'クライアントに表示する名前';

  @override
  String get keyAliasInvalid =>
      '許可された対象を選び、空白やパターンを含まない 120 バイト以内の一意の名前を入力してください。';

  @override
  String get keyConcurrency => '同時リクエスト数';

  @override
  String get providerLimits => 'リクエストの上限';

  @override
  String get providerLimitsHelp =>
      'アカウントまたは API キーごとに全モデルで上限を共有します。空欄の場合はプラグインの既定値があれば適用します。0 で上限を解除します。';

  @override
  String get providerRpm => '1 分あたりのリクエスト数';

  @override
  String get providerActiveAccounts => '同時使用アカウント数';

  @override
  String get providerQueueSize => '待機リクエスト数';

  @override
  String get providerQueueWait => '最大待機時間（秒）';

  @override
  String get providerOverridesHelp =>
      'アカウントやキー別の同時リクエスト数です。空欄でプロバイダーの上限を継承し、0 で上限を解除します。';

  @override
  String get keyConcurrencyHelp =>
      '1～1,000 を入力します。空欄の場合は無制限です。上限に達すると、応答が完了するまで後続のリクエストは順番に待機します。';

  @override
  String get keySessions => 'アクティブな会話数';

  @override
  String get keySessionsHelp =>
      '1～1,000 を入力します。空欄の場合は無制限です。上限に達しても既存の会話は続行できます。30 分間操作がないと枠が解放されます。';

  @override
  String get keyTemporary => '一時キー';

  @override
  String get keyMinutes => '有効期間（1～43,200 分）';

  @override
  String get keyExpiry => '有効期限';

  @override
  String get keyParent => '発行元のキー';

  @override
  String get keyIssuer => '一時キーの発行を許可';

  @override
  String get keyIssuerHelp => '一時キーは発行元のキーの権限を継承し、予算を共有します。追加の制限はキーごとに適用されます。';

  @override
  String get shareLanHelp =>
      'すべてのインターフェースで HTTP を受け付けます。リモート接続には名前付きゲートウェイキーが必要です。';

  @override
  String get allowedIps => '許可する IP または CIDR 範囲（1 行に 1 件、空欄ですべて許可）';

  @override
  String get keyExclude => '次の選択を除外';

  @override
  String get keyNoModels => 'すべてのモデルを拒否';

  @override
  String get keyNoMcp => 'すべての MCP サーバーを拒否';

  @override
  String get mcpRouterHelp =>
      '認証済みクライアントはローカルコマンドを含むライブラリのツールを実行できます。キーごとにアクセスを制限できます。保存時に対応プロジェクトの設定を自動更新します。ルーティングには固定ポートが必要です。';

  @override
  String get keyLimits => '使用量の上限';

  @override
  String get keyResetLimit => '使用量をリセット';

  @override
  String get keyAddLimit => '上限を追加';

  @override
  String keyReserved(String amount) {
    return '予約済み $amount';
  }

  @override
  String get keyAccountWindow => 'アカウントの割り当て期間';

  @override
  String get keyCustom => '既存のクライアントキー（任意）';

  @override
  String get keyCustomHelp =>
      '空欄の場合は自動生成します。空白を含まず、sk-forge- で始まらない 8～256 文字の印字可能な ASCII 文字を使用してください。';

  @override
  String get keyCountCache => 'キャッシュ読み取りを含める';

  @override
  String get keyPeriodHelp =>
      '期間を選ぶか、時間（5h）または日数（10d）を入力します。トークンと費用の上限を個別または両方に設定できます。有効な上限はすべて適用されます。';

  @override
  String get keyRename => '名前を変更';

  @override
  String get rotateKey => 'キーを再発行';

  @override
  String get rotateKeyHelp => '現在のキーは新しいリクエストに使えなくなります。';

  @override
  String get keyAccounts => '許可するアカウント';

  @override
  String get keyAll => '制限なし';

  @override
  String get keyOnce => 'キーは一度だけ表示されます。今すぐコピーしてください。';

  @override
  String get keyScopeHelp =>
      '空のリストはすべてを許可します。グループはそのグループ経由のアクセスを許可します。アカウント制限はフォールバックにも適用されます。';

  @override
  String get otelHelp =>
      '所要時間、モデルとプロバイダーの ID、クライアントの種類、ステータス、トークン数、推定費用をコレクターに送信します。プロンプト、応答、セッション ID、アカウント名は送信しません。';

  @override
  String get otelEndpoint => 'コレクターのベース URL';

  @override
  String get otelInvalid =>
      '認証情報、クエリ、フラグメントを含まない HTTP または HTTPS の URL を入力してください。';

  @override
  String get otelMetrics => '遅延とトークン数のヒストグラムをエクスポート';

  @override
  String get otelFailures => '未完了の OTLP エクスポート';

  @override
  String get cacheReadPrice => 'キャッシュ読み取り';

  @override
  String get cacheWritePrice => 'キャッシュ書き込み';

  @override
  String get cacheWriteHour => 'キャッシュ書き込み（1 時間）';

  @override
  String get contextRate => '長いコンテキストの料金';

  @override
  String get contextAbove => '入力トークン数のしきい値（超過時に適用）';

  @override
  String get invalidPriceThreshold => '他の段階で使用していない正の整数を入力してください。';

  @override
  String get priceStart => '開始時刻';

  @override
  String get priceEnd => '終了時刻';

  @override
  String get priceMultiplier => '料金倍率';

  @override
  String get priceWindow => '時間帯別料金（UTC）';

  @override
  String get priceWindowHelp =>
      '最初に一致する時間帯の倍率をプロバイダー料金に掛けます。曜日やモデルが空欄の場合はすべてが対象です。日をまたぐ場合は開始日の曜日を使います。';

  @override
  String get tokenReasoning => '推論';

  @override
  String get estimatedCost => '推定費用';

  @override
  String get usageBreakdown => '使用量の内訳';

  @override
  String get bySession => 'セッション別';

  @override
  String get byAccount => 'プロバイダーとアカウント別';

  @override
  String get byModel => 'モデル別';

  @override
  String get contextUsed => 'コンテキスト使用率';

  @override
  String get affinityDefault => 'プロバイダーの設定を使用';

  @override
  String get affinityTurn => '1 ターンの間ルートを維持';

  @override
  String get affinityStrict => 'ルートを固定し、利用できない場合はエラーを返す';

  @override
  String get usageHistory => 'ローカル使用履歴';

  @override
  String get syncUsage => '使用量を同期';

  @override
  String get syncUsageHelp =>
      '先にローカル使用履歴を有効にしてください。暗号化した日次ファイルは WebDAV または S3 に 90 日間保存されます。API プロバイダー、モデル、クライアント名、時刻、状態、トークン数、費用、割り当て残量を共有します。個人のサブスクリプション、プロンプト、キー、セッションはこの端末に残ります。';

  @override
  String get sharedUsage => '全端末の使用量';

  @override
  String get byDevice => '端末別';

  @override
  String get thisDevice => 'この端末';

  @override
  String get quotaHistory => '割り当て残量の履歴';

  @override
  String get noQuotaHistory => '過去 45 日間の割り当て残量の記録はありません。';

  @override
  String get usageHistoryHelp =>
      'リクエストのメタデータとトークン数を 30 日間保存します。セッション ID はハッシュ化されます。';

  @override
  String usageDays(int days) {
    return '過去 $days 日間';
  }

  @override
  String usageCounts(int requests, int retried, int failed, int cancelled) {
    return 'リクエスト $requests 件 · 再試行で成功 $retried 件 · 失敗 $failed 件 · キャンセル $cancelled 件';
  }

  @override
  String get usageIncomplete => '欠落または読み取れない記録';

  @override
  String get usageOther => 'その他の項目';

  @override
  String routeBodyError(String kind) {
    String _temp0 = intl.Intl.selectLogic(kind, {
      'cancelled': '応答をキャンセル',
      'incomplete': '応答が不完全',
      'other': '応答に失敗',
    });
    return '$_temp0';
  }

  @override
  String get byProviderKey => 'プロバイダーキー別';

  @override
  String get byDay => '日別';

  @override
  String get restoreRedactions => '応答とツールの引数でマスクした値を復元する';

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
  String get chatgptSubscription => 'ChatGPT サブスクリプション · Codex';

  @override
  String get chatgptSubscriptionHelp =>
      'この端末で ChatGPT を使うには Codex でログインします。名前付きゲートウェイキーからは利用できません。';

  @override
  String get chatgptConnect => 'ChatGPT に接続';

  @override
  String get codexLocalFound => 'Codex の ChatGPT ログインを検出しました';

  @override
  String get codexLocalAdd => '既存のサブスクリプションを追加';

  @override
  String get codexLocalLinked => 'ローカルの Codex に接続済み';

  @override
  String get codexLocalHelp =>
      'Codex の ChatGPT 利用枠を使えるのは端末の所有者のみです。切断しても Codex のログインは維持されます。';

  @override
  String get codexLocalUnavailable =>
      '連携したアカウントが変わったか、ログアウトしています。Codex に再ログインするか、切断して現在のアカウントを追加してください。';

  @override
  String get codexLocalMissing =>
      'ChatGPT ログインが見つかりません。Codex にログインして再読み込みするか、ここで個別にログインしてください。';

  @override
  String get codexLocalCheckFailed =>
      'Codex のログインを確認できませんでした。再読み込みするか、ここで個別にログインしてください。';

  @override
  String get chatgptConnected =>
      'ローカルの Codex プロファイルは設定済みです。モデル一覧を更新してアクセス権を確認してください。';

  @override
  String get chatgptDeviceHelp =>
      '信頼できる端末で確認用 URL を開き、このワンタイムコードを入力してください。Crabforge がログインを自動検出します。';

  @override
  String get chatgptBrowserHelp =>
      'OpenAI のサイトでログインを完了してください。Crabforge が自動検出します。';

  @override
  String get chatgptUseDeviceCode => 'デバイスコードを使用';

  @override
  String get chatgptOpenVerification => 'OpenAI のログイン画面を開く';

  @override
  String get antigravitySubscriptionHelp =>
      'Google アカウントは公式 CLI でご利用ください。ゲートウェイのモデルを使うには、クイック設定で Antigravity CLI を選択します。';

  @override
  String get agyDisconnectProfile => '以前のプロファイルからログアウト';

  @override
  String get planConsole => 'サブスクリプション管理画面を開く';

  @override
  String get chatgptCopyUrl => '確認用 URL をコピー';

  @override
  String get chatgptCopyCode => 'デバイスコードをコピー';

  @override
  String get chatgptDisconnect => 'ログアウト';

  @override
  String get mcpAddExecutable => 'ネイティブ実行ファイルを追加';

  @override
  String get duplicateGroup => 'このグループ ID は既に使われています。';

  @override
  String get addProvider => 'プロバイダーを追加';

  @override
  String get newGroup => '新規グループ';

  @override
  String get routingTemplates => 'ルーティングテンプレート';

  @override
  String get templateHelp =>
      'メンバー、戦略、ルール、分類器のいずれかを編集するまで、グループはカタログの変更に合わせて更新されます。';

  @override
  String get templateName => 'グループ名（任意）';

  @override
  String get templateClassifier => '分類器';

  @override
  String get templateSmart => 'タスクの難易度に応じて選択';

  @override
  String get templateThrifty => '低価格を優先し、高い推論強度が必要な場合に切り替え';

  @override
  String get templateSteady => '障害時に別のプロバイダーへ切り替え';

  @override
  String get templatePlan => 'サブスクリプションとトークンプランを優先';

  @override
  String get templateFast => '最速のプロバイダーを優先';

  @override
  String get templateEven => '同じモデルのプロバイダーを順番に使用';

  @override
  String get templateNeedsProviders => '2 社以上のプロバイダーからチャットモデルを追加してください。';

  @override
  String get templateNeedsCheap => 'より安価なチャットモデルを追加してください。';

  @override
  String get templateNeedsPlan => 'サブスクリプションまたはトークンプランを追加してください。';

  @override
  String get templateNeedsClassifier => '分類に対応したモデルを追加してください。';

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
  String get providerPresets => 'API プロバイダー';

  @override
  String get searchProviders => '設定済みのプロバイダーを検索';

  @override
  String get noMatchingProviders => '検索条件に一致するプロバイダーがありません。';

  @override
  String providerModelCount(int count) {
    return 'モデル $count 件';
  }

  @override
  String providerRouting(String id) {
    return '$id 経由でリクエストを送信';
  }

  @override
  String get webVerifiedStatus => 'ログイン確認済み';

  @override
  String get removeProvider => 'プロバイダーを削除';

  @override
  String get webProviders => 'ブラウザープロキシ';

  @override
  String get directApi => '公式 API に接続';

  @override
  String get directApiHelp =>
      '通常のゲートウェイリクエストにはプロバイダーの公開 API を使用します。API の認証情報と請求は、ウェブアカウントとは別に管理します。';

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
  String get importOfflineModel => 'GGUF モデルをインポート';

  @override
  String get localAgent => 'ローカルエージェント';

  @override
  String get localAgentSetup => 'このセッションでエージェントが読み取れるスキルやフォルダーを選択してください。';

  @override
  String get localAgentFolder => '読み取り専用フォルダーを選択';

  @override
  String get localAgentSkillLabel => 'スキル';

  @override
  String get localAgentBegin => 'セッションを開始';

  @override
  String get localAgentReset => '新しいセッション';

  @override
  String get localAgentPrompt => 'ローカルエージェントにメッセージを送信';

  @override
  String get localAgentWebModel => 'ウェブ相談用モデル';

  @override
  String get localAgentWebPrimaryHelp =>
      'このサイトには、会話と、以下で許可したファイルやスキルから得た結果が送信される場合があります。';

  @override
  String get localAgentWebOff => 'オフ';

  @override
  String get localAgentWebHelp => 'メッセージの先頭に /web を付けると、その質問だけを選択したサイトに送信します。';

  @override
  String get localAgentWebHint => '/web 質問内容';

  @override
  String get agentReview => 'ウェブレビュー';

  @override
  String get agentReviewGoal => 'レビューの目的';

  @override
  String get agentReviewExcerpt => 'コード抜粋';

  @override
  String get agentReviewFormat => '回答形式（任意）';

  @override
  String get agentReviewPrivacy =>
      'コピー前にマスク済みの内容を確認し、ブラウザーから手動で送信してください。ログイン情報は読み取りません。';

  @override
  String get agentReviewCopy => '依頼をコピー';

  @override
  String get agentReviewReply => 'ウェブの回答を貼り付け';

  @override
  String get agentReviewImport => '取り込んで続行';

  @override
  String get agentReviewSkip => 'レビューをスキップ';

  @override
  String get agentReviewDiscard => 'レビューを破棄';

  @override
  String get agentReviewPause => '一時停止';

  @override
  String get agentReviewResume => 'モデルに再送信';

  @override
  String get agentReviewSaved => '回答を端末に保存しました。再試行すると再度課金される場合があります。';

  @override
  String get agentReviewContext =>
      '端末に暗号化して保存します。続行すると、依頼とセッションの文脈が選択したモデルに送信されます。';

  @override
  String get localAgentSend => '送信';

  @override
  String get localAgentStop => '応答を停止';

  @override
  String get localAgentOutputLimit => 'モデルの出力上限に達しました。';

  @override
  String get localAgentYou => 'あなた';

  @override
  String get localAgentClose => 'セッションを閉じる';

  @override
  String get offlineModelId => 'モデル ID';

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
  String get routeAwaiting => 'プロバイダーの応答待ち';

  @override
  String get routeCancelled => '応答前にキャンセル';

  @override
  String get routeUnknownClient => '不明なクライアント';

  @override
  String routeElapsed(int milliseconds) {
    return '$milliseconds ミリ秒';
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
  String get routeRequests => '記録済みリクエスト';

  @override
  String get routeInProgress => '処理中';

  @override
  String get routeAdditionalAttempts => '追加の試行';

  @override
  String get routeFailedRequests => '失敗したリクエスト';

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
