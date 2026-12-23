// ignore: unused_import
import 'package:intl/intl.dart' as intl;

import 'app_localizations.dart';

// ignore_for_file: type=lint

/// The translations for Chinese (`zh`).
class AppLocalizationsZh extends AppLocalizations {
  AppLocalizationsZh([String locale = 'zh']) : super(locale);

  @override
  String get subscriptionUsage => '订阅用量';

  @override
  String get registerSubscriptionPlugin => '注册订阅插件';

  @override
  String get connectCopilot => '连接 GitHub Copilot';

  @override
  String get copilotAdapterFile => '选择 Crabforge Copilot 适配器';

  @override
  String get copilotRuntimeFile => '选择 Copilot 官方运行时可执行文件';

  @override
  String get subscriptionPluginTrust => '请注册你信任的本地可执行文件。';

  @override
  String get subscriptionPluginBrowser => '请在浏览器中完成登录。';

  @override
  String get subscriptionQuotaUnknown => '暂未获取剩余额度';

  @override
  String get subscriptionAccountUnavailable => '暂未获取账号状态';

  @override
  String get providerAdvanced => '高级设置';

  @override
  String get providerProtocol => 'API 协议';

  @override
  String get providerApiKey => 'API 密钥（可选）';

  @override
  String get invalidProviderApiKey => '请输入不含空格的可打印 ASCII 字符，最多 4096 个。';

  @override
  String get customProvider => '自定义供应商';

  @override
  String get providerApiKeyHelp => '密钥保存在 Crabforge 本机数据目录。留空会保留现有凭据。';

  @override
  String get quickClientSetup => '快速连接客户端';

  @override
  String get quickClientSetupHelp => '选择检测到的客户端，查看推荐供应商并连接到本机网关。';

  @override
  String get clientCliReady => '已检测到 CLI';

  @override
  String get clientAppReady => '已检测到桌面应用';

  @override
  String get clientProfileFound => '已检测到本机配置';

  @override
  String get clientNotDetected => '未检测到 CLI';

  @override
  String get clientInstallGuide => '安装指南';

  @override
  String configureProvider(String name) {
    return '配置 $name';
  }

  @override
  String get copyLaunchCommand => '复制启动命令';

  @override
  String get clientLaunchHelp => '启动网关，然后在项目目录中运行复制的命令。';

  @override
  String get clientFixedPort => '在「网关」中设置固定监听端口，即可配置客户端或复制启动命令。';

  @override
  String get configureClient => '写入客户端配置';

  @override
  String get configureClientHelp => '将网关地址和模型目录添加到客户端配置。可使用默认位置，也可选择已有文件。';

  @override
  String get chooseClientConfig => '选择文件';

  @override
  String get openCodeConfigured =>
      '在 OpenCode 中执行 /reload，再用 /connect 输入网关密钥，并通过 /models 选择 Crabforge 模型。';

  @override
  String get harnessConfigured =>
      '将网关密钥设置到环境变量后重新打开 DeepSeek Harness。settings.yaml 使用 CRABFORGE_API_KEY，Cordis 补丁使用 CRABFORGE_GATEWAY_KEY。';

  @override
  String get shellClientConfigured => '在终端运行复制的命令，即可使用网关密钥打开此配置。';

  @override
  String get clientCommandCopied => '已复制启动命令';

  @override
  String get clientConnectionSettings => '连接参数';

  @override
  String get harnessSetupHelp =>
      '在 DeepSeek Harness 打开「设置 → 模型 → 添加自定义供应商」。填入下方的供应商 ID、基础地址、协议和模型 ID，再粘贴 Crabforge 客户端密钥。';

  @override
  String get workBuddySetupHelp =>
      '在 WorkBuddy 打开「设置 → 模型 → 添加模型」，选择「自定义」。在高级设置中开启「自定义协议」，然后填写下方的完整接口地址、模型 ID 和 Crabforge 客户端密钥。运行智能体任务时开启工具调用。';

  @override
  String get harnessGatewayHelp => '启动网关后即可复制客户端密钥。';

  @override
  String get accountUsage => '账号与余额';

  @override
  String get agyUsageHelp =>
      '在已登录的 Antigravity CLI 中使用 /usage 查看模型额度和重置时间，或用 /credits 查看 AI 积分余额。';

  @override
  String get agyOpenCli => '打开 Antigravity CLI';

  @override
  String get agyManualSignIn => '使用授权码登录';

  @override
  String get agyAuthorizationHelp =>
      'CLI 无法打开浏览器时，可在浏览器中访问终端显示的 Google 授权地址，然后将授权码输入 CLI。账号和地区的可用性由 Google 判定。';

  @override
  String get agySignInRequired => '请先打开 Antigravity CLI 登录，再回到这里刷新用量。';

  @override
  String get agyLaunchFailed => '无法打开 Antigravity CLI。请检查终端和 Antigravity 设置。';

  @override
  String get agySharedGateway =>
      'Antigravity CLI 当前使用桌面端网关。如需使用 Google 账号，请关闭该网关或联系管理员。你仍可直接启动指定的 Crabforge 模型。';

  @override
  String get usageRefresh => '刷新用量';

  @override
  String get usageApiBlocked => '供应商返回余额不足，当前无法调用 API。';

  @override
  String get usageApiBalance => 'API 余额';

  @override
  String get extensions => '扩展';

  @override
  String get privacyGuard => 'Rust 隐私钩子';

  @override
  String get privacyGuardHelp =>
      '阻止提交含有已识别密钥或邮箱地址的提示词。客户端的 PATH 中须有 crabforge-cli。';

  @override
  String get requestRedaction => '发往上游前脱敏';

  @override
  String get requestRedactionHelp =>
      '转发前遮盖 JSON 中常见的 API 密钥、Bearer 令牌、私钥和电子邮件地址。开启后暂停表单文件上传。';

  @override
  String get requestRedactionRunning => '停止网关后可以修改脱敏设置。';

  @override
  String get noSubscriptionUsage => '供应商未返回此密钥的用量窗口。';

  @override
  String quotaUsed(String amount) {
    return '已用 $amount';
  }

  @override
  String quotaBalance(String amount) {
    return '剩余余额 $amount';
  }

  @override
  String quotaReset(String time) {
    return '下次重置于 $time';
  }

  @override
  String get quotaSeparate => '独立额度或超额计费';

  @override
  String quotaWindow(String kind) {
    String _temp0 = intl.Intl.selectLogic(kind, {
      'allowance': '额度',
      'month': '月度',
      'session': '会话额度',
      'extra': '额外用量',
      'monthly': '月度点数',
      'purchased': '已购点数',
      'free': '免费点数',
      'credits': '点',
      'videos': '个视频',
      'other': '额度',
    });
    return '$_temp0';
  }

  @override
  String quotaDuration(String unit, String amount) {
    String _temp0 = intl.Intl.selectLogic(unit, {
      'days': '$amount 天',
      'hours': '$amount 小时',
      'other': '$amount 分钟',
    });
    return '$_temp0';
  }

  @override
  String get memorySync => '同步记忆';

  @override
  String get backupBucket => 'S3 存储桶和目录';

  @override
  String get backupAzureContainer => 'Azure 存储账户、容器和目录';

  @override
  String get backupAzureEndpoint => 'Blob 服务端点 URL（可选）';

  @override
  String get backupAzureCredential => '容器 SAS URL、SAS 令牌或存储账户密钥';

  @override
  String get backupEndpoint => '服务端点 URL（AWS 可留空）';

  @override
  String get backupRegion => '签名区域（可选）';

  @override
  String get backupPathStyle => '将存储桶名称放在 URL 路径中';

  @override
  String get backupAccessKey => '访问密钥 ID';

  @override
  String get backupSecretKey => '访问密钥 Secret';

  @override
  String get backupRepository => 'GitHub 私有仓库和目录';

  @override
  String get backupBranch => '分支（可选）';

  @override
  String get backupToken => '具有 Contents 读写权限的仓库令牌';

  @override
  String get memorySyncUrl => 'WebDAV 目录或备份地址';

  @override
  String get memorySyncUser => 'WebDAV 用户名（可选）';

  @override
  String get memorySyncPassword => 'WebDAV 密码';

  @override
  String get memorySyncPassphrase => '备份加密口令';

  @override
  String get memorySyncPreview => '预览';

  @override
  String get memorySyncApply => '应用同步';

  @override
  String get memorySyncComplete => '同步完成';

  @override
  String get syncSaved => '已保存的同步位置';

  @override
  String get syncSave => '保存此同步位置';

  @override
  String get syncReplace => '替换已保存的同步位置';

  @override
  String get syncSaveHelp => '应用同步后，凭据将保存在此设备上。定时同步仅在网关运行时执行。';

  @override
  String get syncInterval => '同步间隔';

  @override
  String get syncManual => '仅手动同步';

  @override
  String get syncNow => '立即同步';

  @override
  String get syncForget => '移除同步位置';

  @override
  String get syncFailed => '上次同步失败。';

  @override
  String get syncLast => '上次同步成功';

  @override
  String get syncNext => '下次尝试';

  @override
  String get syncRetryAfter => '可重试时间';

  @override
  String get syncUnavailable => '无法读取已保存的凭据。你仍可进行一次性同步，或移除该同步位置后重新保存。';

  @override
  String memorySyncChanges(
    String downloaded,
    String updated,
    String removed,
    String uploaded,
  ) {
    return '下载 $downloaded 项 · 更新 $updated 项 · 移除 $removed 项 · 上传 $uploaded 项';
  }

  @override
  String get memoryTidy => '夜间整理记忆';

  @override
  String get memoryTidyHelp =>
      '启用后，网关会在本地时间凌晨 3 点后开始整理。已保存的记忆会发送到所选模型路由，以识别重复和过时的条目。手写及置顶记忆受到保护。';

  @override
  String get memoryTidyRun => '立即整理';

  @override
  String get memoryTidyUndo => '撤销上次整理';

  @override
  String memoryTidyChanged(String count) {
    return '已更改的记忆（$count）';
  }

  @override
  String memoryTidyRestored(String count) {
    return '已撤销的更改（$count）';
  }

  @override
  String get interfaceFont => '界面字体';

  @override
  String get importSlashCommands => '导入斜杠命令';

  @override
  String get commandImportSource => 'Markdown 或 TOML 文件、本地文件夹或 Git URL';

  @override
  String get commandChooseFile => '选择命令文件';

  @override
  String get projectHookAssignment => '编辑项目钩子分配';

  @override
  String get sharedSubagents => '共享子代理';

  @override
  String get importSubagents => '导入子代理';

  @override
  String get subagentImportSource => 'Markdown 文件、本地文件夹或 Git 地址';

  @override
  String get subagentChooseFile => '选择 Markdown 文件';

  @override
  String get subagentChooseFolder => '选择来源文件夹';

  @override
  String get subagentScanSource => '扫描来源';

  @override
  String get subagentImportTruncated => '只扫描了部分来源。选择范围更小的文件夹可查看其余文件。';

  @override
  String subagentImportStatus(String status) {
    String _temp0 = intl.Intl.selectLogic(status, {
      'update': '有可用更新',
      'unchanged': '已导入',
      'edited': '已保留本地编辑',
      'other': '',
    });
    return '$_temp0';
  }

  @override
  String get findNativeResources => '查找已有文件';

  @override
  String get noNativeResources => '未找到已有文件';

  @override
  String get nativeResourceScanLimit => '显示扫描到的前 512 个文件。';

  @override
  String get adoptResourceDetails =>
      'Crabforge 会在原位置管理此文件。取消分配给该客户端时，可能会移除未被修改的文件。';

  @override
  String get agentSubagents => '子代理';

  @override
  String get agentCommands => '斜杠命令';

  @override
  String get addSubagent => '添加子代理';

  @override
  String get addSlashCommand => '添加斜杠命令';

  @override
  String get resourceUserScope => '用户配置';

  @override
  String get noAgentResources => '暂无条目';

  @override
  String get resourcePlacements => '发布详情';

  @override
  String get agentResourceName => '名称';

  @override
  String get agentResourceDescription => '说明';

  @override
  String get agentResourcePrompt => '提示词';

  @override
  String get resourceSkillNames => '技能名称，每行一个';

  @override
  String get resourceMcpNames => 'MCP 服务器名称，每行一个';

  @override
  String get commandArgumentHelp =>
      '用 \$ARGUMENTS 表示全部参数。在兼容客户端中，可以用 \$1、\$2 等表示单个参数。';

  @override
  String get agentHooks => '钩子';

  @override
  String get syncHooks => '同步钩子定义';

  @override
  String get syncHooksHelp =>
      '同步命令、触发事件、匹配条件和超时时间。客户端和项目分配仅保存在本机。请先核对下载的命令，再分配钩子。';

  @override
  String get addHook => '添加钩子';

  @override
  String get editHook => '编辑钩子';

  @override
  String get adoptHook => '接管钩子';

  @override
  String get noHooks => '尚未保存钩子';

  @override
  String get installedHooks => '客户端配置中的钩子';

  @override
  String get removeInstalledHook => '移除已安装的钩子';

  @override
  String get hookBackups => '钩子备份';

  @override
  String get restoreHookBackup => '恢复钩子备份';

  @override
  String get hookBackupRestored => '已恢复';

  @override
  String get hookBackupChanged => '客户端配置已更改';

  @override
  String get hookBackupUnavailable => '原配置或文件不可用';

  @override
  String get hookName => '钩子名称';

  @override
  String get hookDescription => '说明（可选）';

  @override
  String get hookEvent => '触发事件';

  @override
  String get hookMatcher => '匹配条件';

  @override
  String get hookAllTools => '所有工具';

  @override
  String get hookShellTool => 'Shell 命令';

  @override
  String get hookEditTool => '文件编辑';

  @override
  String get hookCommand => '客户端执行的命令';

  @override
  String get hookTimeout => '超时秒数（可选）';

  @override
  String get hookTurnEnd => '回合结束';

  @override
  String get hookAfterTool => '工具运行后';

  @override
  String get hookBeforeTool => '工具运行前';

  @override
  String get hookPrompt => '提交提示词时';

  @override
  String get hookSessionStart => '会话开始';

  @override
  String get hookExisting => '已有相同钩子';

  @override
  String get hookConflict => '已保留现有钩子';

  @override
  String get agentEnvironment => '环境变量';

  @override
  String get syncEnvironment => '同步变量名';

  @override
  String get syncEnvironmentHelp =>
      '仅同步变量名。变量值和客户端分配保留在本机。请先在本机填写下载的变量，再分配给客户端。';

  @override
  String get noEnvironmentVariables => '尚未保存环境变量';

  @override
  String get addVariable => '添加变量';

  @override
  String get editVariable => '编辑变量';

  @override
  String get variableName => '变量名称';

  @override
  String get variableValue => '值';

  @override
  String get showVariableValue => '显示值';

  @override
  String get hideVariableValue => '隐藏值';

  @override
  String get nativeVariableExists => '已设置';

  @override
  String get nativeVariableConflict => '已保留现有值';

  @override
  String get memoryLibrary => '记忆';

  @override
  String get agentRules => '规则';

  @override
  String get agentSkills => '技能';

  @override
  String get skillGroups => '技能分组';

  @override
  String get editSkillGroup => '编辑技能分组';

  @override
  String get skillGroupHelp => '已在其他组的技能会移入本组。客户端分配保持不变。';

  @override
  String get ungroupSkills => '解散分组';

  @override
  String get ungroupedSkills => '未分组';

  @override
  String get noMatchingSkills => '没有匹配的技能';

  @override
  String get skillGroupsSkipped => '已跳过分组变更。请确认组内技能均可用，并核对新增或不兼容的分组。';

  @override
  String get importSkill => '导入技能';

  @override
  String get applySkills => '应用技能';

  @override
  String get noSkills => '尚未导入技能';

  @override
  String get editSkill => '编辑技能分配';

  @override
  String get skillSourceFolder => '本地文件夹或 Git URL';

  @override
  String get checkSkillUpdate => '检查更新';

  @override
  String get browseRepositorySkills => '浏览来源技能';

  @override
  String get noRepositorySkills => '此来源没有其他可导入的技能。';

  @override
  String get dismissSkillCandidate => '忽略此技能';

  @override
  String get skillUpToDate => '技能文件已是最新版本。';

  @override
  String get skillUpdateAvailable => '有新的技能文件。选择重新导入文件即可应用。';

  @override
  String get skillRemovedUpstream => '所选目录已不包含 SKILL.md。';

  @override
  String get installedSkills => '已安装的技能';

  @override
  String get adoptSkill => '交由 Crabforge 管理';

  @override
  String get adoptSkillHint => 'Crabforge 会保存文件副本并管理此文件夹。取消分配时，内容未变的文件夹可能会被移除。';

  @override
  String get mcpLibrary => 'MCP 库';

  @override
  String get mcpOAuthClient => 'OAuth 公共客户端 ID（可选）';

  @override
  String get mcpAccountLabel => '账号名称';

  @override
  String get mcpAddAccount => '添加账号';

  @override
  String get mcpExpired => '请重新登录以恢复访问';

  @override
  String get mcpOAuthHelp => '在浏览器中完成登录。登录期间，仅本机网关所有者可使用此服务。留空客户端 ID 可自动注册。';

  @override
  String get assignMcpServer => '分配到此项目';

  @override
  String get unassignMcpServer => '取消此项目的分配';

  @override
  String get syncMcpLibrary => '同步分配';

  @override
  String get syncMcpDefinitions => '同步服务器定义';

  @override
  String get syncCommands => '同步斜杠命令';

  @override
  String get syncSubagents => '同步子代理';

  @override
  String get syncResourcesHelp =>
      '同步用户资源库中的定义。下载后默认不分配，请核对提示词后再分配给客户端或项目。预览显示提示词大小和内容指纹。';

  @override
  String get syncResourcesSkipped => '已跳过正在使用、包含敏感信息、不兼容或待核对的定义';

  @override
  String get syncMcpDefinitionsHelp =>
      '核对加密备份中的服务器定义。下载的服务器默认停用，登录信息和项目分配保留在本机。请通过环境变量引用凭据。';

  @override
  String get syncMcpDefinitionsSkipped => '为保留本机设置或凭据而跳过的服务器';

  @override
  String get refreshSkill => '重新导入文件';

  @override
  String get projectMcp => '项目 MCP';

  @override
  String get addMcpServer => '添加 MCP 服务器';

  @override
  String get editMcpServer => '编辑 MCP 服务器';

  @override
  String get noMcpServers => '尚未配置 MCP 服务器';

  @override
  String get mcpServerName => '服务器名称';

  @override
  String get mcpShared => '启用 MCP 路由时通过网关连接';

  @override
  String get mcpOnDemand => '工具超过 10 个时，为不支持工具搜索的客户端按需加载';

  @override
  String get mcpSessionAgents => '允许本机 MCP 客户端搜索和读取以下智能体的对话与工具输出';

  @override
  String get mcpKeepAlive => '空闲时保持服务运行';

  @override
  String get mcpIdle => '空闲超时时间（秒）';

  @override
  String get mcpDisabledTools => '禁用的工具（用逗号分隔）';

  @override
  String get addRule => '添加规则';

  @override
  String get editRule => '编辑规则';

  @override
  String get syncRules => '应用规则';

  @override
  String get syncRuleDefinitions => '同步规则';

  @override
  String get syncSkills => '同步技能';

  @override
  String get syncPlugins => '同步插件包';

  @override
  String get syncPluginsHelp =>
      '合并加密备份中的完整插件目录。请先核对下载的文件，再将插件分配给项目。来源、安装状态和项目分配记录仅保存在本机。';

  @override
  String get syncSkillsHelp =>
      '同步分组、SKILL.md 及配套文件，包括脚本。来源路径和客户端分配仅保存在本机。请核对下载的文件后再分配技能。';

  @override
  String get syncRuleDefinitionsHelp =>
      '同步 Markdown 正文和文件匹配模式。下载后默认不分配，请核对正文和适用范围后再选择客户端。没有匹配模式的规则适用于所有对话。';

  @override
  String get noRules => '暂无已保存的规则';

  @override
  String get ruleName => '规则名称';

  @override
  String get ruleBody => 'Markdown 指令';

  @override
  String get rulePaths => '路径模式（可选，每行一个）';

  @override
  String get ruleRequired => '此项为必填项。';

  @override
  String ruleStatus(String value) {
    String _temp0 = intl.Intl.selectLogic(value, {
      'applied': '已应用',
      'pending': '待应用',
      'removed': '已移除',
      'conflict': '已保留现有文件',
      'other': '无法应用',
    });
    return '$_temp0';
  }

  @override
  String get agentSessions => '本地会话';

  @override
  String get allAgents => '所有 Agent';

  @override
  String get noAgentSessions => '未找到本地会话';

  @override
  String unreadableSessions(int count) {
    return '无法读取的会话文件（$count）';
  }

  @override
  String get copySessionId => '复制会话 ID';

  @override
  String get sessionWorkingFolder => '工作目录';

  @override
  String get sessionProfileFolder => '配置目录';

  @override
  String get distillTitle => '提炼记忆';

  @override
  String get distillPreview => '发送到所选模型路由前，请检查下方的用户消息。新记忆将保存为待审核状态。';

  @override
  String get distillSend => '发送给模型';

  @override
  String get distillEmpty => '没有发现新的候选记忆。';

  @override
  String get memorySourceQuote => '会话原文引用';

  @override
  String get agentInstructions => '用户指令';

  @override
  String get instructionSets => '指令集';

  @override
  String get linkInstructions => '关联 Markdown 文件';

  @override
  String get linkedInstructionsHelp =>
      '发布时读取文件的最新内容。关联的指令集仅保留在本机。请直接编辑源文件来修改正文。';

  @override
  String get followInstructions => '关联文件变化时自动更新此客户端';

  @override
  String get stopFollowingInstructions => '停止自动更新关联文件';

  @override
  String get instructionSetIdHelp =>
      '请输入唯一的 ID，最多 128 个字符。以英文字母或数字开头，也可使用英文句点、连字符和下划线。';

  @override
  String get addInstructionSet => '新建指令集';

  @override
  String get editInstructionSet => '编辑指令集';

  @override
  String get instructionSetHelp => '已启用的指令集会按顺序合并给所选客户端。预览后可替换当前客户端的托管指令。';

  @override
  String get instructionExtra => '客户端专属补充';

  @override
  String get publishInstructions => '发布指令';

  @override
  String get noInstructions => '尚未为此客户端选择指令';

  @override
  String get syncInstructions => '同步指令集';

  @override
  String get syncInstructionsHelp =>
      '同步名称和 Markdown 正文。下载的指令集默认关闭。客户端分配、专属补充和发布操作仅在本机生效。';

  @override
  String get moveEarlier => '上移';

  @override
  String get moveLater => '下移';

  @override
  String get antigravitySharedInstructions =>
      'Antigravity 和 agy 共用此文件。发布记忆后，两个客户端都能读取全局记忆和 agy 专属记忆的摘要。';

  @override
  String get agentMemoryDigest => '用户记忆';

  @override
  String get agentMemoryDigestHelp => '发布后，全局记忆和此 Agent 的记忆将写入该 Agent 的用户指令。';

  @override
  String get autoPublishAgentMemory => '每日发布记忆';

  @override
  String get autoPublishAgentMemoryHelp => '网关运行时，每日将生效的记忆更新到此文件的摘要中。';

  @override
  String get agentMemoryDigestEmpty => '没有可发布的有效全局记忆或 Agent 记忆。';

  @override
  String get projectMemory => '项目记忆';

  @override
  String get publishMemory => '发布摘要';

  @override
  String get projectMemoryHelp => '发布后，能访问此指令文件的人都能读取摘要。';

  @override
  String get projectMemoryEmpty => '此项目没有可发布的有效记忆。';

  @override
  String get searchMemories => '搜索记忆';

  @override
  String get unreadableMemories => '无法读取的记忆文件';

  @override
  String get noMemoriesFound => '没有符合条件的记忆';

  @override
  String get addMemory => '添加记忆';

  @override
  String get editMemory => '编辑记忆';

  @override
  String get memoryScope => '适用范围';

  @override
  String get memoryTags => '标签，每行一个';

  @override
  String get memoryWhy => '原因（可选）';

  @override
  String get memoryKindLabel => '类型';

  @override
  String get memoryStateLabel => '状态';

  @override
  String get pinMemory => '置顶记忆';

  @override
  String memoryKind(String value) {
    String _temp0 = intl.Intl.selectLogic(value, {
      'profile': '个人信息',
      'preference': '偏好',
      'rule': '规则',
      'reference': '参考',
      'fact': '事实',
      'procedure': '流程',
      'episode': '事件',
      'other': '类型',
    });
    return '$_temp0';
  }

  @override
  String memoryState(String value) {
    String _temp0 = intl.Intl.selectLogic(value, {
      'active': '有效',
      'candidate': '待确认',
      'archived': '已归档',
      'superseded': '已替代',
      'other': '全部状态',
    });
    return '$_temp0';
  }

  @override
  String get projectInstructions => '项目指令';

  @override
  String get projectFolder => '项目文件夹';

  @override
  String get openProject => '打开项目';

  @override
  String get restoreInstructions => '恢复上一版本';

  @override
  String get relayFallback => '直连失败时使用的中继电路地址（可选）';

  @override
  String get listView => '列表视图';

  @override
  String get gridView => '网格视图';

  @override
  String get gatewayProtocol => '网关协议';

  @override
  String get nativeModelProtocol => '使用各模型的原生协议';

  @override
  String get roleModels => '角色模型';

  @override
  String get roleModelId => '模型 ID';

  @override
  String get resetRole => '重置角色';

  @override
  String get syncModelCatalog => '同步模型目录';

  @override
  String get thinkingLevels => '思考级别';

  @override
  String get sessionThinking => '会话思考级别';

  @override
  String get mcpVision => 'MCP 图像识别';

  @override
  String get mcpGeneration => 'MCP 图像与视频生成';

  @override
  String get mcpImageModel => '图像生成模型';

  @override
  String get mcpVideo => '允许生成视频';

  @override
  String get mcpVideoModel => '视频生成模型';

  @override
  String get mcpWebSearch => '网页搜索与读取';

  @override
  String get mcpWebSearchHelp =>
      '关闭 MCP 路由后，Codex 仍可搜索。启用路由后，MCP 客户端可使用搜索和网页读取工具。';

  @override
  String get mcpSearchCount => '默认搜索结果数';

  @override
  String get mcpMergeSearch => '添加并行搜索服务…';

  @override
  String get mcpFallbackSearch => '添加备用搜索服务…';

  @override
  String get searchFallbackHelp =>
      '备用服务按顺序尝试。主服务额度耗尽、余额不足或受到限流，且所有备用服务均失败时，网关还可尝试最多两家其他已授权供应商。';

  @override
  String get searchApiPlan => '额外的搜索 API';

  @override
  String get searchApiFirst => '优先使用搜索 API';

  @override
  String get managedSearch => '在对话中使用网关搜索';

  @override
  String get managedSearchHelp => '对话和 Codex 的实时网页搜索使用此方案。固定账号、缓存和索引查询仍走原路由。';

  @override
  String get codexWebRunKeep => '保留配置文件中的设置';

  @override
  String get codexWebRunLive => '实时搜索';

  @override
  String get codexWebRunCached => '仅使用缓存';

  @override
  String get codexWebRunHelp => '新配置默认关闭搜索。实时搜索通过网关执行，仅使用缓存时需要兼容的中转站。';

  @override
  String get searchApiOrderHelp => '首选方式失败后，网关会把查询发给另一方。搜索完成但没有匹配结果时，查询结束。';

  @override
  String get mcpOptionalKey => '可选';

  @override
  String get mcpKeySelection => 'API 密钥选择方式';

  @override
  String get mcpRotateKeys => '轮换密钥';

  @override
  String get mcpOrderedKeys => '按顺序使用密钥';

  @override
  String get thinkingAuto => '自动';

  @override
  String get thinkingMinimal => '最低';

  @override
  String get thinkingLow => '低';

  @override
  String get thinkingMedium => '中';

  @override
  String get thinkingHigh => '高';

  @override
  String get thinkingExtraHigh => '很高';

  @override
  String get thinkingMax => '最高';

  @override
  String get ompProfile => 'Oh My Pi 配置档案';

  @override
  String get advisorSettings => '顾问设置';

  @override
  String get advisorReview => '审阅时机';

  @override
  String get advisorWait => '开始等待的待审阅数量';

  @override
  String get advisorWake => '恢复运行所需的最低问题级别';

  @override
  String get inheritSetting => '使用默认设置';

  @override
  String get everyTurn => '每一轮';

  @override
  String get runEnd => '运行结束时';

  @override
  String get allReviews => '等待所有审阅完成';

  @override
  String get minorNote => '小问题';

  @override
  String get concernNote => '需关注的问题';

  @override
  String get blockerNote => '阻塞问题';

  @override
  String get memberPatterns => '模型匹配规则，每行一条';

  @override
  String get automaticDistillation => '自动提炼记忆';

  @override
  String get automaticDistillationHelp =>
      '网关运行时，Crabforge 会将近期无活动会话的用户消息发送给所选模型路由。生成的候选记忆可在记忆库中审核。';

  @override
  String get distillationEnabled => '已启用';

  @override
  String get distillationLookback => '回溯天数';

  @override
  String get allSessions => '所有已列出的会话';

  @override
  String get distillationRun => '立即读取';

  @override
  String distillationStarted(String date, String time) {
    return '上次开始于 $date $time';
  }

  @override
  String distillationSummary(String attempted, String read, String proposed) {
    return '尝试 $attempted 次 · 已读 $read 个会话 · 新增 $proposed 条候选记忆';
  }

  @override
  String get reviewMemoryCandidates => '审核候选记忆';

  @override
  String get pluginBundles => '共享插件库';

  @override
  String get piProjectPackages => 'Pi 项目包';

  @override
  String get claudeProjectPackages => 'Claude Code 项目插件';

  @override
  String get codexProjectPackages => 'Codex 项目插件';

  @override
  String get antigravityProjectPackages => 'Antigravity 项目插件';

  @override
  String get workspacePluginConfirm => '打开这个受信任的项目时，客户端可以运行已审核插件中的代码。';

  @override
  String get claudePackageConfirm =>
      'Claude Code 将为此项目安装已审核的插件。打开项目时，Claude Code 可以运行插件钩子。';

  @override
  String get piPackageConfirm => '打开受信任的项目时，Pi 可以运行包中的扩展。';

  @override
  String get piExportAssignments => '导出分配';

  @override
  String get piApplyAssignments => '应用分配';

  @override
  String get piAssignmentsTooLarge => '分配文件超过 1 MiB。';

  @override
  String piPackageStatus(String status) {
    String _temp0 = intl.Intl.selectLogic(status, {
      'available': '可分配',
      'applied': '已分配',
      'pending': '可同步',
      'detached': '包已从库中移除',
      'conflict': '已保留现有条目',
      'other': '',
    });
    return '$_temp0';
  }

  @override
  String get importPluginBundle => '导入插件包';

  @override
  String get previewPluginBundle => '预览插件包';

  @override
  String get pluginBundleSource => '插件目录、清单文件或 Git URL';

  @override
  String get noPluginBundles => '尚未保存插件包。';

  @override
  String get otherPluginEntries => '其他清单条目';

  @override
  String get noBundleResources => '此文件中没有资源。';

  @override
  String get copyBundleResource => '复制到资源库';

  @override
  String get bundleResourceCopied => '已复制到资源库';

  @override
  String get openPluginArchive => '打开 TAR 归档';

  @override
  String get exportPluginArchive => '导出插件归档';

  @override
  String get pluginArchiveSaved => '插件归档已保存';

  @override
  String get pluginCatalog => '浏览插件';

  @override
  String get noAvailablePlugins => '这些市场中没有可安装的插件。';

  @override
  String get exportPluginSettings => '导出插件设置';

  @override
  String get importPluginSettings => '导入插件设置';

  @override
  String get claudePlugins => 'Claude Code 插件';

  @override
  String get pluginMarketplaces => '插件市场';

  @override
  String get addPluginMarketplace => '添加插件市场';

  @override
  String get pluginSource => '插件市场路径或网址';

  @override
  String get installPlugin => '安装插件';

  @override
  String get nativePluginRegistry => '原生插件目录';

  @override
  String get nativePluginOpenIndex => '打开目录文件';

  @override
  String get nativePluginSearch => '搜索插件';

  @override
  String get nativePluginNoResults => '没有匹配的插件';

  @override
  String get nativePluginUnavailable => '没有适用于当前平台的可执行文件';

  @override
  String get nativePluginDigest => '发布方提供的 SHA-256';

  @override
  String get nativePluginRuntime => '选择本机运行时';

  @override
  String get pluginLocalProfile => '允许插件使用本机 CLI 的现有登录';

  @override
  String get pluginVerifiedBundle => '我已核验发行包，使用随附的 SHA-256';

  @override
  String get pluginStandardBilling =>
      '仅使用智谱或 Z.ai 标准 API，按量计费。不可使用 Coding Plan 订阅密钥。';

  @override
  String get pluginFreeModels => '通过 OpenCode CLI 仅接入 Zen 零价格对话模型';

  @override
  String get nativePluginTrust => '插件会以当前用户权限运行。请在安装前核实发布方。';

  @override
  String get updatePlugin => '更新插件';

  @override
  String get enablePlugin => '启用插件';

  @override
  String get disablePlugin => '禁用插件';

  @override
  String get pluginEnabled => '已启用';

  @override
  String get noClaudePlugins => '当前作用域没有已安装的 Claude Code 插件。';

  @override
  String get shareGroup => '复制路由组以分享';

  @override
  String get groupCopied => '路由组已复制到剪贴板';

  @override
  String get importGroup => '导入路由组';

  @override
  String get sharedGroupText => '路由组分享文本';

  @override
  String get replaceGroup => '替换 ID 相同的已有路由组';

  @override
  String get missingMembers => '本机缺少的成员';

  @override
  String get replacedMembers => '已替换的成员';

  @override
  String routeSession(String id) {
    return '会话 $id';
  }

  @override
  String get enableGroup => '启用路由组';

  @override
  String get disableGroup => '停用路由组';

  @override
  String get listGroupModels => '在客户端模型目录中显示成员模型';

  @override
  String get copyGroup => '复制路由组';

  @override
  String get groupNote => '路由组备注（可选）';

  @override
  String get firstContentSeconds => '首段内容超时（秒）';

  @override
  String get groupFirstContentHelp => '0 继承设置，-1 等待当前成员。';

  @override
  String get defaultFirstContentHelp => '路由组的默认设置。0 或 -1 表示等待每个成员。';

  @override
  String get invalidFirstContent => '请输入 -1 到 2147483647 之间的整数。';

  @override
  String get groupPatienceSeconds => '繁忙重试时限（秒）';

  @override
  String get groupPatienceHelp => '0 表示继承，-1 表示关闭重试。';

  @override
  String get groupRoutingRules => '路由规则（JSON）';

  @override
  String get invalidGroupRoutingRules => '请输入规则 JSON 数组，或包含 rules 数组的 JSON 对象。';

  @override
  String get classifyTimeoutSeconds => '分类器超时（秒）';

  @override
  String get classifyTimeoutHelp => '请输入 1 至 60 秒，0 表示默认的 15 秒。';

  @override
  String get defaultGroupPatienceHelp => '0 表示 60 秒，-1 表示关闭重试。';

  @override
  String get invalidGroupPatience => '请输入 -1 到 240 之间的整数。';

  @override
  String get enableMember => '启用成员';

  @override
  String get disableMember => '停用成员';

  @override
  String get manualRouting => '手动选择成员';

  @override
  String get selectMember => '使用此成员';

  @override
  String get providerCatalogs => 'models.dev 目录 ID（可选）';

  @override
  String get anthropicAuthHeader => 'Anthropic API 密钥请求头';

  @override
  String get deepseekNativeFetch => '允许 DeepSeek Flash 在搜索时读取网页';

  @override
  String get providerSearches => '此服务商的 Messages 或 Responses 接口支持网页搜索';

  @override
  String get automaticAuthHeader => '自动选择';

  @override
  String get autoGroups => '将不同供应商的同一模型自动分组';

  @override
  String get restoreGroup => '恢复路由组';

  @override
  String get vertexProject => 'Vertex AI 项目设置';

  @override
  String get cloudProjectId => 'Google Cloud 项目 ID';

  @override
  String get vertexLocation => 'Vertex AI 区域';

  @override
  String get googleCredentials => 'ADC 凭证文件（可选）';

  @override
  String get impersonateAccount => '要模拟的服务账号（可选）';

  @override
  String get models => '模型';

  @override
  String get modelCopied => '已复制模型 ID';

  @override
  String get noModelsFound => '没有匹配的模型';

  @override
  String get routingStrategy => '路由策略';

  @override
  String get listedOrder => '按列表顺序';

  @override
  String get weightedOrder => '加权轮询';

  @override
  String get quotaSoonest => '额度最早重置优先';

  @override
  String get quotaLeastUsed => '用量最低优先';

  @override
  String get quotaPace => '每小时可用周额度最高优先';

  @override
  String get quotaPaceDrain => '按到期速率逐个用完账号额度';

  @override
  String get routeReceiving => '正在接收响应';

  @override
  String get routeFirstToken => '首个词元';

  @override
  String get routeQueued => '排队耗时';

  @override
  String get routeTierAsked => '请求等级';

  @override
  String get routeTierSent => '发送等级';

  @override
  String get sentModel => '实际提交模型';

  @override
  String get listedModelId => '目录模型 ID';

  @override
  String get modelApi => '上游 API';

  @override
  String get modelSpeed => '服务等级';

  @override
  String get inheritTier => '继承默认等级';

  @override
  String get offerFast => '向客户端提供 Fast 选项';

  @override
  String get offerFastHelp => '适用于支持 Fast 但未在目录中列出该等级的中转服务。默认服务等级保持不变。';

  @override
  String get clientSpeeds => '按客户端设置服务等级';

  @override
  String get memberSpeeds => '按成员设置服务等级';

  @override
  String get tierUnavailable => '当前 API 不支持此等级';

  @override
  String get listedModelIdHelp => '客户端和路由组使用此 ID。清空后恢复供应商的原始 ID。';

  @override
  String get sentModelHelp =>
      '用 * 代表目录中的模型 ID，清空后继承默认值。适用于 Chat、Responses、Messages 及 Messages 的 token 计数。';

  @override
  String get usageCredits => '消耗积分';

  @override
  String get usageWebSearches => '联网搜索次数';

  @override
  String get usagePageReads => '网页读取次数';

  @override
  String get creditRate => '每次请求积分';

  @override
  String get routeTierServed => '上游报告等级';

  @override
  String get routeUpstreamStop => '上游停止原因';

  @override
  String get routeCheap => '已配置单价最低优先';

  @override
  String get keyRoutingFollow => '沿用路由组策略';

  @override
  String get quotaDrain => '按顺序逐个用完账号额度';

  @override
  String get routeFree => '免费模型优先，其余按列表顺序';

  @override
  String get routeExpiring => '优先使用即将到期的免费额度，其次按重置时间';

  @override
  String get routeFreeCheap => '优先使用即将到期的免费额度，其次按价格';

  @override
  String get routeSmall => '优先选择能容纳请求的最小上下文';

  @override
  String get routeFast => '近期流式响应最快优先';

  @override
  String get accountFirst => '移至账号列表首位';

  @override
  String get accountCap => '额度使用上限';

  @override
  String get accountExcluded => '排除的模型 ID，每行一个';

  @override
  String get accountPool => '以下设置对插件的全部账号生效';

  @override
  String get accountAffinity => '会话与账号绑定';

  @override
  String get accountPrefer => '优先沿用上次的账号';

  @override
  String get accountSession => '分散新会话并沿用账号';

  @override
  String get accountStrict => '固定账号，不可用时返回错误';

  @override
  String get reportedTokens => '已上报用量（词元）';

  @override
  String get modelProfiles => '客户端模型方案';

  @override
  String get syncProfiles => '同步模型方案';

  @override
  String get syncProviders => '同步供应商';

  @override
  String get syncProvidersHelp =>
      '同步 HTTPS API 地址和模型目录。新增供应商默认停用，密钥和登录信息保留在本机。其他设备更改地址或删除供应商时，本机配置会保留。';

  @override
  String get syncProvidersSkipped => '已跳过仅限本机、配置不兼容或在一端被移除的供应商';

  @override
  String get syncSettings => '同步网关设置';

  @override
  String get syncAgents => '同步当前模型';

  @override
  String get syncAgentsHelp =>
      '同步已连接客户端当前选择的模型和支持的推理强度。请在应用前核对变更。账号和已保存的模型方案单独管理。';

  @override
  String get syncAgentsSkipped => '已跳过未连接、模型不可用或涉及个人账号的客户端';

  @override
  String get syncAgentFiles => '同步客户端偏好';

  @override
  String get syncAgentFilesHelp =>
      '合并 Claude Code、Codex 和 Pi 现有配置中支持的偏好设置。请在应用前核对权限和沙箱变更。定时同步会跳过这些变更。账号和模型保留在本机。';

  @override
  String get syncAgentFilesSkipped => '已跳过的文件和偏好设置';

  @override
  String get geminiGatewayHelp =>
      '保存后可用 agent gemini --saved 启动所选网关模型。网关使用独立的 Gemini CLI 配置，保留你的 Google 登录设置。';

  @override
  String get agyGatewayHelp =>
      '保存后可用 agent agy --saved 启动所选网关模型。直接运行 agent agy 仍使用 Google 账号。Antigravity CLI 的原生设置保留在本机。';

  @override
  String get agySubagent => '子代理模型';

  @override
  String get agyFastTools => '工作区批量工具';

  @override
  String get agyFastToolsHelp =>
      '适用于可信项目。Antigravity CLI 和桌面端可批量搜索、读取和编辑文件，执行终端命令，并在新会话中加入项目摘要。更改后请重启 Antigravity。';

  @override
  String get agyRequestedModel => '使用 agy 请求的模型';

  @override
  String get agySubagentHelp =>
      '子代理、集群工作进程和主会话选用内置 Gemini 模型时，网关会转到这里选择的模型或分组。目标不可用或密钥无权访问时，仍使用原请求的模型。';

  @override
  String get syncSettingsHelp => '同步路由超时、图像与视频模型及搜索偏好。凭据、网络访问权限和隐私设置保留在本机。';

  @override
  String get searchFallbacks => '备用搜索服务商和模型';

  @override
  String get modelProfileName => '方案名称';

  @override
  String get modelProfileHelp =>
      '分别选择各客户端的模型列表。支持默认模型的客户端会使用列表首项。应用方案会更新所选客户端的配置文件。';

  @override
  String get applyModelProfile => '应用方案';

  @override
  String get tokenInput => '输入';

  @override
  String get tokenOutput => '输出';

  @override
  String get tokenCache => '缓存读取 / 写入';

  @override
  String get tokenRates => '每百万 token 单价（美元）';

  @override
  String get modelLimits => '模型设置';

  @override
  String get contextWindow => '上下文窗口';

  @override
  String get outputLimit => '最大输出 token 数';

  @override
  String get limitHelp => '可输入 128k、1m 等 token 数量。清空字段即可继承默认值。';

  @override
  String get invalidLimit => '请输入 1 至 4,294,967,295 之间的 token 数量。';

  @override
  String get usageAlias => '用量统计别名';

  @override
  String get usageAliasHelp => '各供应商均按此模型 ID 归并用量，每次请求仍按原模型计价。清空即可移除别名。';

  @override
  String get largestWindow => '成员中的最大窗口';

  @override
  String get smallestWindow => '成员中的最小窗口';

  @override
  String get fixedWindow => '自定义窗口';

  @override
  String get compactAt => '自动压缩阈值（token）';

  @override
  String get longConversations => '长对话设置';

  @override
  String get compactHelp =>
      '模型、供应商和路由组的压缩阈值优先生效。通用策略设为自动时，Grok Build 默认使用自身的压缩规则。重新应用已保存的方案可更新客户端文件。';

  @override
  String get compactPolicy => '自动压缩策略';

  @override
  String get sharedPolicy => '通用策略';

  @override
  String get compactPercent => '触发压缩时的窗口占用比例（%）';

  @override
  String get percentRange => '请输入 1 至 100 的整数。';

  @override
  String get defaultWindow => '目录默认窗口';

  @override
  String get fullWindow => '最大可用窗口';

  @override
  String get clientWindows => '客户端上下文窗口';

  @override
  String get clientWindowsHelp =>
      '单独设置各客户端看到的窗口。清空字段可恢复默认值。重新应用已保存的配置方案可更新客户端文件。';

  @override
  String get catalogRates => '目录单价';

  @override
  String get otelExport => 'OTLP 导出';

  @override
  String get gatewayKeys => '网关密钥';

  @override
  String get keyAdd => '添加密钥';

  @override
  String get keyGroups => '账号组';

  @override
  String get keyGroupExport => '导出加密备份';

  @override
  String get keyGroupImport => '导入加密备份';

  @override
  String get keyGroupSync => '同步账号组';

  @override
  String get keyGroupLocal => '本机变更';

  @override
  String get keyGroupRemote => '远端存储变更';

  @override
  String get keyGroupUnchanged => '无变更';

  @override
  String routeServedModel(String model) {
    return '上游返回的模型 $model';
  }

  @override
  String get keyAddGroup => '添加账号组';

  @override
  String get keyShareQuotas => '允许在本机查询授权范围内的额度';

  @override
  String get keyShareMemory => '允许通过 MCP 读写共享记忆';

  @override
  String get keyChatOnly => '模型列表仅显示对话模型';

  @override
  String get shareLan => '在局域网共享';

  @override
  String get keyAdmin => '网关管理权限';

  @override
  String get keyAdminLocal => '仅限本机';

  @override
  String get keyAdminAny => '本机和共享网络';

  @override
  String get keyAdminHelp => '管理员可以创建密钥、修改预算、编辑路由组和账号组。';

  @override
  String get keyReadOnly => '只读访问';

  @override
  String get keyReadOnlyHelp => '仅允许查询用量、上限及已授权的额度和请求动态。开启后会移除管理和签发权限。';

  @override
  String get keyFollow => '跟随网关设置';

  @override
  String get keyServiceTier => 'OpenAI 服务等级';

  @override
  String get keyTierFollow => '跟随客户端请求';

  @override
  String get keyTierStandard => '标准';

  @override
  String get keyAliases => '模型别名';

  @override
  String get keyAliasesHelp => '为此密钥指定模型或路由组的显示名称。权限和预算仍按原模型或路由组执行。';

  @override
  String get keyAliasAdd => '选择要设置别名的模型或路由组';

  @override
  String get keyAliasName => '客户端显示名称';

  @override
  String get keyAliasInvalid => '请选择有权使用的目标。别名不能重复，最长 120 字节，不能包含空格或匹配模式。';

  @override
  String get keyConcurrency => '并发请求数';

  @override
  String get providerLimits => '请求上限';

  @override
  String get providerLimitsHelp =>
      '每个账号或 API 密钥单独计数，所有模型共用上限。留空时沿用插件提供的默认值。填 0 可解除该项限制。';

  @override
  String get providerRpm => '每分钟请求数';

  @override
  String get providerActiveAccounts => '同时使用的账号数';

  @override
  String get providerQueueSize => '排队请求数';

  @override
  String get providerQueueWait => '最长等待时间（秒）';

  @override
  String get providerOverridesHelp => '可为账号或密钥单独设置并发请求数。留空则沿用供应商上限，填 0 表示不限制。';

  @override
  String get keyConcurrencyHelp => '填写 1–1000，留空表示不限。达到上限后，新请求按顺序排队，直到有响应结束。';

  @override
  String get keySessions => '活跃会话数';

  @override
  String get keySessionsHelp =>
      '填写 1–1000，留空表示不限。达到上限后，已有会话仍可继续。会话空闲 30 分钟后释放名额。';

  @override
  String get keyTemporary => '临时密钥';

  @override
  String get keyMinutes => '有效期（1–43200 分钟）';

  @override
  String get keyExpiry => '到期时间';

  @override
  String get keyParent => '签发密钥';

  @override
  String get keyIssuer => '允许签发临时密钥';

  @override
  String get keyIssuerHelp => '临时密钥继承签发方的权限并共用其预算。为临时密钥单独设置的限制也会生效。';

  @override
  String get shareLanHelp => '在所有网络接口上监听 HTTP 请求。远程客户端必须使用单独签发的网关密钥。';

  @override
  String get allowedIps => '允许的 IP 或 CIDR 网段，每行一项，留空允许全部地址';

  @override
  String get keyExclude => '排除下方选取的账号或账号组';

  @override
  String get keyNoModels => '禁止访问所有模型';

  @override
  String get keyNoMcp => '禁止访问所有 MCP 服务器';

  @override
  String get mcpRouterHelp =>
      '通过身份验证的客户端可以调用库中的工具，包括本机命令。可按网关密钥限制权限。保存时自动更新支持的项目配置。项目通过网关调用工具时需要固定端口。';

  @override
  String get keyLimits => '用量上限';

  @override
  String get keyResetLimit => '重置用量';

  @override
  String get keyAddLimit => '添加上限';

  @override
  String keyReserved(String amount) {
    return '已预留 $amount';
  }

  @override
  String get keyAccountWindow => '账号配额窗口';

  @override
  String get keyCustom => '现有客户端密钥（可选）';

  @override
  String get keyCustomHelp =>
      '留空可自动生成。自定义密钥须为 8 至 256 个可打印 ASCII 字符，不含空格，且不能以 sk-forge- 开头。';

  @override
  String get keyCountCache => '计入缓存读取量';

  @override
  String get keyPeriodHelp =>
      '选择日、周、月或累计窗口，也可输入小时数（5h）或天数（10d）。可分别设置 token 和费用上限，所有窗口同时生效。';

  @override
  String get keyRename => '重命名';

  @override
  String get rotateKey => '轮换密钥';

  @override
  String get rotateKeyHelp => '轮换后，旧密钥将无法用于新请求。';

  @override
  String get keyAccounts => '允许使用的账号';

  @override
  String get keyAll => '不限制';

  @override
  String get keyOnce => '完整密钥仅显示一次，请立即复制。';

  @override
  String get keyScopeHelp => '列表留空表示不限制。选择路由组仅授权通过该组访问。账号限制同样适用于回退请求。';

  @override
  String get otelHelp =>
      '向收集器发送请求耗时、模型与供应商 ID、客户端类型、状态、token 用量和估算费用。提示词、回复、会话 ID 和账号名称仅保留在本机。';

  @override
  String get otelEndpoint => '收集器基础地址';

  @override
  String get otelInvalid => '请使用不含凭据、查询参数或片段的 HTTP 或 HTTPS 地址。';

  @override
  String get otelMetrics => '导出延迟和 token 用量直方图';

  @override
  String get otelFailures => '未完整导出的 OTLP 记录';

  @override
  String get cacheReadPrice => '缓存读取';

  @override
  String get cacheWritePrice => '缓存写入';

  @override
  String get cacheWriteHour => '缓存写入（1 小时）';

  @override
  String get contextRate => '长上下文价格';

  @override
  String get contextAbove => '输入词元数超过';

  @override
  String get invalidPriceThreshold => '请输入正整数，且不能与其他档位的阈值重复。';

  @override
  String get priceStart => '开始时间';

  @override
  String get priceEnd => '结束时间';

  @override
  String get priceMultiplier => '价格倍率';

  @override
  String get priceWindow => '分时计价（UTC）';

  @override
  String get priceWindowHelp => '首个匹配时段的倍率与提供商倍率相乘。星期或模型留空表示全部适用。跨午夜的时段按开始日计算。';

  @override
  String get tokenReasoning => '推理';

  @override
  String get estimatedCost => '预估费用';

  @override
  String get usageBreakdown => '用量明细';

  @override
  String get bySession => '按会话';

  @override
  String get byAccount => '按供应商和账号';

  @override
  String get byModel => '按模型';

  @override
  String get contextUsed => '上下文占用';

  @override
  String get affinityDefault => '沿用供应商设置';

  @override
  String get affinityTurn => '同一轮内沿用路由';

  @override
  String get affinityStrict => '固定路由，不可用时返回错误';

  @override
  String get usageHistory => '本地用量历史';

  @override
  String get syncUsage => '同步用量';

  @override
  String get syncUsageHelp =>
      '请先启用本地用量历史。WebDAV 或 S3 上的加密日文件保留 90 天。共享 API 供应商、模型、客户端名称、时间、状态、令牌数、费用和额度读数。个人订阅、提示词、密钥和会话保留在本机。';

  @override
  String get sharedUsage => '跨设备用量';

  @override
  String get byDevice => '按设备';

  @override
  String get thisDevice => '本机';

  @override
  String get quotaHistory => '额度历史';

  @override
  String get noQuotaHistory => '最近 45 天没有额度读数。';

  @override
  String get usageHistoryHelp => '保存 30 天的请求元数据和 token 用量。会话 ID 仅保留哈希值。';

  @override
  String usageDays(int days) {
    return '最近 $days 天';
  }

  @override
  String usageCounts(int requests, int retried, int failed, int cancelled) {
    return '请求 $requests 次 · 重试成功 $retried 次 · 失败 $failed 次 · 取消 $cancelled 次';
  }

  @override
  String get usageIncomplete => '记录丢失或无法读取';

  @override
  String get usageOther => '其他条目';

  @override
  String routeBodyError(String kind) {
    String _temp0 = intl.Intl.selectLogic(kind, {
      'cancelled': '响应已取消',
      'incomplete': '响应不完整',
      'other': '响应失败',
    });
    return '$_temp0';
  }

  @override
  String get byProviderKey => '按上游密钥';

  @override
  String get byDay => '按日期';

  @override
  String get restoreRedactions => '在回复和工具参数中还原脱敏值';

  @override
  String get memberWeight => '成员权重';

  @override
  String get invalidWeight => '请输入 1 到 1000 之间的整数。';

  @override
  String get providers => '供应商';

  @override
  String get routes => '路由';

  @override
  String get groups => '路由组';

  @override
  String get gateway => '网关';

  @override
  String get language => '语言';

  @override
  String get systemLanguage => '跟随系统';

  @override
  String confirmRemove(String value) {
    return '移除 $value？';
  }

  @override
  String get cancel => '取消';

  @override
  String get remove => '移除';

  @override
  String get save => '保存';

  @override
  String get webLogin => '网页登录';

  @override
  String get webSignOut => '退出登录';

  @override
  String get webSwitchAccount => '切换账号';

  @override
  String get loginHelp => '在 Chrome 中完成登录，然后回到这里验证账号。';

  @override
  String get doubaoLoginHelp =>
      '在 Chrome 中登录豆包，然后回到这里验证。验证后，Chrome 窗口会自动转到后台并保持登录会话。';

  @override
  String get doubaoLoginVerified => '已验证豆包登录。专用 Chrome 会话正在后台运行。';

  @override
  String get closeLogin => '验证登录';

  @override
  String get webLoginVerified => '已验证网页登录';

  @override
  String webLoginCatalogWarning(String reason) {
    return '登录已验证，模型刷新失败：$reason';
  }

  @override
  String get chatgptSubscription => 'ChatGPT 订阅 · Codex';

  @override
  String get chatgptSubscriptionHelp =>
      '通过 Codex 登录 ChatGPT，仅供本机所有者使用。命名网关密钥无法访问此账号。';

  @override
  String get chatgptConnect => '连接 ChatGPT';

  @override
  String get codexLocalFound => '已检测到本机 ChatGPT 登录';

  @override
  String get codexLocalAdd => '添加已有订阅';

  @override
  String get codexLocalLinked => '已连接本机 Codex';

  @override
  String get codexLocalHelp =>
      '使用本机 Codex 的 ChatGPT 额度，仅限本机所有者。断开连接会保留 Codex 登录。';

  @override
  String get codexLocalUnavailable => '原账号已退出或变更。请在 Codex 中重新登录，或断开后添加当前账号。';

  @override
  String get codexLocalMissing => '未检测到 ChatGPT 登录。可在 Codex 中登录后重新加载，或在此单独登录。';

  @override
  String get codexLocalCheckFailed => '无法核对本机 Codex 登录。请重新加载，或在此单独登录。';

  @override
  String get chatgptConnected => '已配置本机 Codex 账号。点击「读取模型」可核对当前权限。';

  @override
  String get chatgptDeviceHelp =>
      '在受信任的设备上打开验证地址并输入一次性验证码。Crabforge 会自动检测授权结果。';

  @override
  String get chatgptBrowserHelp => '在 OpenAI 网站完成登录。Crabforge 会自动检测授权结果。';

  @override
  String get chatgptUseDeviceCode => '使用设备码';

  @override
  String get chatgptOpenVerification => '打开 OpenAI 登录页';

  @override
  String get antigravitySubscriptionHelp =>
      '在官方 CLI 中使用 Google 账号。如需使用网关模型，请在「快速连接客户端」中选择 Antigravity CLI。';

  @override
  String get agyDisconnectProfile => '退出旧配置中的账号';

  @override
  String get planConsole => '打开订阅控制台';

  @override
  String get chatgptCopyUrl => '复制验证地址';

  @override
  String get chatgptCopyCode => '复制设备码';

  @override
  String get chatgptDisconnect => '退出登录';

  @override
  String get mcpAddExecutable => '添加原生可执行文件';

  @override
  String get duplicateGroup => '路由组 ID 已存在';

  @override
  String get addProvider => '添加供应商';

  @override
  String get newGroup => '新建组';

  @override
  String get routingTemplates => '路由模板';

  @override
  String get templateHelp => '组成员随模型目录自动更新。手动修改成员、策略、规则或分类器后，组将停止跟随模板。';

  @override
  String get templateName => '组名称（可选）';

  @override
  String get templateClassifier => '分类器';

  @override
  String get templateSmart => '按任务难度分配模型';

  @override
  String get templateThrifty => '低价优先，高推理强度时切换模型';

  @override
  String get templateSteady => '跨供应商故障转移';

  @override
  String get templatePlan => '优先使用订阅和用量套餐';

  @override
  String get templateFast => '优先使用响应最快的供应商';

  @override
  String get templateEven => '在同一模型的供应商之间轮换';

  @override
  String get templateNeedsProviders => '请添加至少两家供应商的对话模型。';

  @override
  String get templateNeedsCheap => '请添加价格更低的对话模型。';

  @override
  String get templateNeedsPlan => '请添加订阅或用量套餐。';

  @override
  String get templateNeedsClassifier => '请添加支持分类的模型。';

  @override
  String get stopToEdit => '网关运行中，停止后可修改配置。';

  @override
  String get reload => '重新加载';

  @override
  String get reloadConfig => '重新读取配置';

  @override
  String providerCount(int count) {
    return '$count 个供应商';
  }

  @override
  String presetCount(int count) {
    return '可选择 $count 个 API 预设，或填写自定义基址';
  }

  @override
  String get providerHelp => '添加上游地址和模型 ID 后，客户端即可通过网关调用。';

  @override
  String get providerPresets => 'API 供应商';

  @override
  String get searchProviders => '搜索已配置的供应商';

  @override
  String get noMatchingProviders => '没有符合条件的供应商。';

  @override
  String providerModelCount(int count) {
    return '$count 个模型';
  }

  @override
  String providerRouting(String id) {
    return '允许请求通过 $id 路由';
  }

  @override
  String get webVerifiedStatus => '登录已验证';

  @override
  String get removeProvider => '移除供应商';

  @override
  String get webProviders => '网页反代';

  @override
  String get directApi => '官方 API 直连';

  @override
  String get directApiHelp => '日常网关请求优先使用厂商公开 API。API 凭据和计费由对应的平台单独管理。';

  @override
  String get webHelp =>
      '安装 Chrome 和匹配的 ChromeDriver。添加网站并验证登录，再到「网关」复制网页反代基址和密钥。';

  @override
  String get webPendingAuthorization => '豆包、千问和腾讯元宝的消费网页接入待平台授权。';

  @override
  String get doubaoBrand => '豆包';

  @override
  String get qwenBrand => '千问';

  @override
  String get yuanbaoBrand => '腾讯元宝';

  @override
  String openOfficialWebSite(String site) {
    return '打开$site官网';
  }

  @override
  String get webApiBase => '网页反代基址';

  @override
  String get copyWebApiBase => '复制网页反代基址';

  @override
  String get importOfflineModel => '导入 GGUF 模型';

  @override
  String get localAgent => '本地智能体';

  @override
  String get localAgentSetup => '可为本次会话选择技能或允许智能体读取的文件夹。';

  @override
  String get localAgentFolder => '选择只读文件夹';

  @override
  String get localAgentSkillLabel => '技能';

  @override
  String get localAgentBegin => '开始会话';

  @override
  String get localAgentReset => '新建会话';

  @override
  String get localAgentPrompt => '给本地智能体发送消息';

  @override
  String get localAgentWebModel => '网页咨询模型';

  @override
  String get localAgentWebPrimaryHelp => '所选网站可收到会话内容，以及你在下方允许读取的文件和技能结果。';

  @override
  String get localAgentWebOff => '关闭';

  @override
  String get localAgentWebHelp => '以 /web 开头发送消息时，只有本次问题会发给所选网站。';

  @override
  String get localAgentWebHint => '/web 你的问题';

  @override
  String get agentReview => '网页审阅';

  @override
  String get agentReviewGoal => '审阅目标';

  @override
  String get agentReviewExcerpt => '代码片段';

  @override
  String get agentReviewFormat => '回复格式（可选）';

  @override
  String get agentReviewPrivacy => '复制前请核对脱敏预览，再自行到浏览器提交。应用不会读取浏览器登录凭据。';

  @override
  String get agentReviewCopy => '复制请求';

  @override
  String get agentReviewReply => '粘贴网页回复';

  @override
  String get agentReviewImport => '导入并继续';

  @override
  String get agentReviewSkip => '跳过网页审阅';

  @override
  String get agentReviewDiscard => '丢弃审阅';

  @override
  String get agentReviewPause => '暂停';

  @override
  String get agentReviewResume => '重试主模型';

  @override
  String get agentReviewSaved => '回复已在本机保存。重试可能再次计费。';

  @override
  String get agentReviewContext => '审阅进度在本机加密保存。继续时，所选主模型将收到请求和会话上下文。';

  @override
  String get localAgentSend => '发送';

  @override
  String get localAgentStop => '停止回复';

  @override
  String get localAgentOutputLimit => '模型已达到输出上限。';

  @override
  String get localAgentYou => '你';

  @override
  String get localAgentClose => '关闭会话';

  @override
  String get offlineModelId => '模型 ID';

  @override
  String webSite(String value) {
    return '$value 网页';
  }

  @override
  String get groupNeedsProvider => '先添加供应商和模型，再建立路由组。';

  @override
  String get groupHelp => '按优先级添加成员。上游限流或服务故障时，网关尝试下一个成员。';

  @override
  String get removeGroup => '移除路由组';

  @override
  String recentAttempts(int count) {
    return '最近 $count 次上游尝试';
  }

  @override
  String get historyLimit => '当前网关进程 · 最多保留 128 条';

  @override
  String get routeAwaiting => '等待上游响应';

  @override
  String get routeCancelled => '响应前已取消';

  @override
  String get routeUnknownClient => '未知客户端';

  @override
  String routeElapsed(int milliseconds) {
    return '$milliseconds 毫秒';
  }

  @override
  String get waiting => '等待客户端发出模型请求。';

  @override
  String get historyHelp => '启动网关后可查看实际路由记录。';

  @override
  String get running => '网关运行中';

  @override
  String get stopped => '网关已停止';

  @override
  String get stop => '停止网关';

  @override
  String get start => '启动网关';

  @override
  String get keyCopied => '已复制网关密钥';

  @override
  String get copyKey => '复制客户端密钥';

  @override
  String get networkSettings => '网络设置';

  @override
  String get browserOrigins => '允许的浏览器来源（每行一个）';

  @override
  String get localPeer => '本机 Peer ID';

  @override
  String get copyPeer => '复制 Peer ID';

  @override
  String get peerCopied => '已复制 Peer ID';

  @override
  String get listenAddress => '监听地址';

  @override
  String get disabled => '已关闭';

  @override
  String get trustedPeers => '受信任节点';

  @override
  String get clients => '客户端连接';

  @override
  String get clientPicker => '客户端';

  @override
  String get clientAddressPending => '启动网关后即可获取此客户端的地址。';

  @override
  String get clientSettings => '客户端设置';

  @override
  String get clientResources => '本地资源';

  @override
  String get supportedClients => '客户端列表';

  @override
  String get noProviderModels => '尚未配置模型';

  @override
  String get noMatchingAttempts => '没有符合搜索条件的请求记录。';

  @override
  String get routeRequests => '已记录请求';

  @override
  String get routeInProgress => '进行中';

  @override
  String get routeAdditionalAttempts => '额外尝试';

  @override
  String get routeFailedRequests => '失败请求';

  @override
  String get agentRoot => '客户端 API 根地址';

  @override
  String get copyRoot => '复制根地址';

  @override
  String get rootCopied => '已复制根地址';

  @override
  String get agentHelp => '使用 Chat Completions 或 Responses 时，请在此地址末尾加上 /v1。';

  @override
  String get tunnel => '远端网关隧道';

  @override
  String get disconnected => '未连接';

  @override
  String get connect => '连接';

  @override
  String get disconnect => '断开';

  @override
  String get apiBase => 'API 基址';

  @override
  String get copyBase => '复制基址';

  @override
  String get baseCopied => '已复制 API 基址';

  @override
  String get changed => '供应商设置已改变，请重新获取模型。';

  @override
  String get catalogRefreshInterval => '模型目录刷新间隔';

  @override
  String get catalogAutoInclude => '自动纳入匹配这些规则的模型';

  @override
  String modelsRead(int count) {
    return '已读取 $count 个模型。可在保存前编辑列表。';
  }

  @override
  String get presetLoaded => '已带入预设模型。可按账户权限编辑。';

  @override
  String get editProvider => '编辑供应商';

  @override
  String get searchPresets => '按名称搜索预设';

  @override
  String get providerId => '供应商 ID';

  @override
  String get renameProvider => '重命名供应商';

  @override
  String get keyEnv => 'API 密钥环境变量';

  @override
  String get keyHint => '本地免密服务或使用 AWS IAM 的 Bedrock 可留空';

  @override
  String get resourceRoot => '资源根地址';

  @override
  String get modelIds => '上游模型 ID，每行一个';

  @override
  String get providerFallback => '备用模型或路由组，按顺序每行一个';

  @override
  String get allowProviderFallback => '允许为其他供应商接替请求';

  @override
  String protocolBase(String value) {
    return '$value 基址';
  }

  @override
  String get catalogUrl => '模型目录完整地址（可选）';

  @override
  String get catalogHint => '留空时使用供应商默认目录';

  @override
  String get readingModels => '正在读取模型';

  @override
  String get readModels => '读取模型目录';

  @override
  String get requiredField => '请填写此项';

  @override
  String get createGroup => '新建路由组';

  @override
  String get editGroup => '编辑路由组';

  @override
  String get groupId => '路由组 ID';

  @override
  String get raisePriority => '提高优先级';

  @override
  String get removeMember => '移除成员';

  @override
  String get addCandidate => '添加候选模型';

  @override
  String get connectRemote => '连接远端网关';

  @override
  String get remoteQuic => '远端 QUIC 地址（含 /p2p/PeerID）';

  @override
  String get localTunnel => '本地隧道监听地址';

  @override
  String get tunnelHelp => '在远端信任本机 Peer ID。客户端连接本地隧道时使用远端的网关密钥。';

  @override
  String get loopback => 'HTTP 回环地址';

  @override
  String get peerListen => 'P2P 监听地址，留空关闭';

  @override
  String get allowedPeers => '允许连接的 Peer ID，每行一个';

  @override
  String get rotateMembers => '轮流选择首选成员';
}
