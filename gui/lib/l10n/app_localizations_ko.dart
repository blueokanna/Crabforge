// ignore: unused_import
import 'package:intl/intl.dart' as intl;

import 'app_localizations.dart';

// ignore_for_file: type=lint

/// The translations for Korean (`ko`).
class AppLocalizationsKo extends AppLocalizations {
  AppLocalizationsKo([String locale = 'ko']) : super(locale);

  @override
  String get subscriptionUsage => '구독 사용량';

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
  String get requestRedaction => '보내는 요청의 민감한 정보 가리기';

  @override
  String get requestRedactionHelp =>
      'Mask common API keys, bearer tokens, private keys and email addresses in JSON before forwarding. Multipart uploads are disabled while redaction is on.';

  @override
  String get requestRedactionRunning =>
      'Stop the gateway to change redaction settings.';

  @override
  String get noSubscriptionUsage => '이 키에 대한 사용 기간이 보고되지 않았습니다.';

  @override
  String quotaUsed(String amount) {
    return '$amount 사용';
  }

  @override
  String quotaBalance(String amount) {
    return '남은 잔액: $amount';
  }

  @override
  String quotaReset(String time) {
    return '$time에 초기화';
  }

  @override
  String get quotaSeparate => '별도 한도 또는 초과 사용 요금';

  @override
  String quotaWindow(String kind) {
    String _temp0 = intl.Intl.selectLogic(kind, {
      'allowance': '할당량',
      'month': '월간',
      'session': '세션 한도',
      'extra': '추가 사용량',
      'monthly': '월간 크레딧',
      'purchased': '구매한 크레딧',
      'free': '무료 크레딧',
      'credits': '크레딧',
      'videos': '동영상',
      'other': '할당량',
    });
    return '$_temp0';
  }

  @override
  String quotaDuration(String unit, String amount) {
    String _temp0 = intl.Intl.selectLogic(unit, {
      'days': '$amount일',
      'hours': '$amount시간',
      'other': '$amount분',
    });
    return '$_temp0';
  }

  @override
  String get memorySync => '메모리 동기화';

  @override
  String get backupBucket => 'S3 버킷 및 폴더';

  @override
  String get backupAzureContainer => 'Azure 계정, 컨테이너 및 폴더';

  @override
  String get backupAzureEndpoint => 'Blob 엔드포인트 URL(선택 사항)';

  @override
  String get backupAzureCredential => '컨테이너 SAS URL, SAS 토큰 또는 계정 키';

  @override
  String get backupEndpoint => '엔드포인트 URL(AWS에서는 선택 사항)';

  @override
  String get backupRegion => '서명 리전(선택 사항)';

  @override
  String get backupPathStyle => 'URL 경로에 버킷 이름 포함';

  @override
  String get backupAccessKey => '액세스 키 ID';

  @override
  String get backupSecretKey => '비밀 액세스 키';

  @override
  String get backupRepository => 'GitHub 비공개 저장소 및 폴더';

  @override
  String get backupBranch => '브랜치(선택 사항)';

  @override
  String get backupToken => 'Contents 읽기 및 쓰기 권한이 있는 토큰';

  @override
  String get memorySyncUrl => 'WebDAV 폴더 또는 백업 URL';

  @override
  String get memorySyncUser => 'WebDAV 사용자 이름(선택 사항)';

  @override
  String get memorySyncPassword => 'WebDAV 암호';

  @override
  String get memorySyncPassphrase => '백업 암호 문구';

  @override
  String get memorySyncPreview => '미리 보기';

  @override
  String get memorySyncApply => '동기화 적용';

  @override
  String get memorySyncComplete => '동기화 완료';

  @override
  String memorySyncChanges(
    String downloaded,
    String updated,
    String removed,
    String uploaded,
  ) {
    return '다운로드 $downloaded개 · 업데이트 $updated개 · 삭제 $removed개 · 업로드 $uploaded개';
  }

  @override
  String get memoryTidy => '야간 메모리 정리';

  @override
  String get memoryTidyHelp =>
      '사용하면 현지 시각 오전 3시 이후에 정리를 시작합니다. 게이트웨이가 저장된 메모리를 선택한 모델 경로로 보내 중복되거나 오래된 내용을 찾습니다. 직접 작성하거나 고정한 메모리는 보호됩니다.';

  @override
  String get memoryTidyRun => '지금 정리';

  @override
  String get memoryTidyUndo => '마지막 정리 취소';

  @override
  String memoryTidyChanged(String count) {
    return '변경된 메모리 ($count)';
  }

  @override
  String memoryTidyRestored(String count) {
    return '되돌린 변경 사항 ($count)';
  }

  @override
  String get interfaceFont => '인터페이스 글꼴';

  @override
  String get importSlashCommands => '슬래시 명령 가져오기';

  @override
  String get commandImportSource => 'Markdown 또는 TOML 파일, 로컬 폴더 또는 Git URL';

  @override
  String get commandChooseFile => '명령 파일 선택';

  @override
  String get projectHookAssignment => '프로젝트 훅 할당 편집';

  @override
  String get sharedSubagents => '공유 하위 에이전트';

  @override
  String get importSubagents => '하위 에이전트 가져오기';

  @override
  String get subagentImportSource => 'Markdown 파일, 로컬 폴더 또는 Git URL';

  @override
  String get subagentChooseFile => 'Markdown 파일 선택';

  @override
  String get subagentChooseFolder => '원본 폴더 선택';

  @override
  String get subagentScanSource => '원본 검색';

  @override
  String get subagentImportTruncated =>
      '원본의 일부만 검색했습니다. 더 많은 파일을 보려면 범위가 좁은 폴더를 선택하세요.';

  @override
  String subagentImportStatus(String status) {
    String _temp0 = intl.Intl.selectLogic(status, {
      'update': '업데이트 가능',
      'unchanged': '이미 가져옴',
      'edited': '로컬 편집 내용 유지',
      'other': '',
    });
    return '$_temp0';
  }

  @override
  String get findNativeResources => '기존 파일 찾기';

  @override
  String get noNativeResources => '기존 파일을 찾을 수 없습니다';

  @override
  String get nativeResourceScanLimit => '찾은 파일 중 처음 512개를 표시합니다.';

  @override
  String get adoptResourceDetails =>
      'Crabforge가 현재 위치에서 이 파일을 관리합니다. 클라이언트 할당을 해제하면 변경되지 않은 파일이 삭제될 수 있습니다.';

  @override
  String get agentSubagents => '하위 에이전트';

  @override
  String get agentCommands => '슬래시 명령';

  @override
  String get addSubagent => '하위 에이전트 추가';

  @override
  String get addSlashCommand => '슬래시 명령 추가';

  @override
  String get resourceUserScope => '사용자 프로필';

  @override
  String get noAgentResources => '저장된 항목이 없습니다';

  @override
  String get resourcePlacements => '게시 세부정보';

  @override
  String get agentResourceName => '이름';

  @override
  String get agentResourceDescription => '설명';

  @override
  String get agentResourcePrompt => '프롬프트';

  @override
  String get resourceSkillNames => '스킬 이름, 한 줄에 하나';

  @override
  String get resourceMcpNames => 'MCP 서버 이름, 한 줄에 하나';

  @override
  String get commandArgumentHelp =>
      '전체 인수에는 \$ARGUMENTS를 사용하고, 호환 클라이언트에서 개별 인수에는 \$1, \$2 등을 사용하세요.';

  @override
  String get agentHooks => '훅';

  @override
  String get addHook => '훅 추가';

  @override
  String get editHook => '훅 편집';

  @override
  String get adoptHook => '훅 가져오기';

  @override
  String get noHooks => '저장된 훅 없음';

  @override
  String get installedHooks => '클라이언트 설정의 훅';

  @override
  String get removeInstalledHook => '설치된 훅 제거';

  @override
  String get hookBackups => '훅 백업';

  @override
  String get restoreHookBackup => '훅 백업 복원';

  @override
  String get hookBackupRestored => '복원됨';

  @override
  String get hookBackupChanged => '클라이언트 설정이 변경됨';

  @override
  String get hookBackupUnavailable => '원래 프로필 또는 파일을 사용할 수 없음';

  @override
  String get hookName => '훅 이름';

  @override
  String get hookDescription => '설명(선택 사항)';

  @override
  String get hookEvent => '이벤트';

  @override
  String get hookMatcher => '일치 조건';

  @override
  String get hookAllTools => '모든 도구';

  @override
  String get hookShellTool => '셸 명령';

  @override
  String get hookEditTool => '파일 편집';

  @override
  String get hookCommand => '클라이언트가 실행하는 명령';

  @override
  String get hookTimeout => '제한 시간(초, 선택 사항)';

  @override
  String get hookTurnEnd => '턴 종료';

  @override
  String get hookAfterTool => '도구 사용 후';

  @override
  String get hookBeforeTool => '도구 사용 전';

  @override
  String get hookPrompt => '프롬프트 제출';

  @override
  String get hookSessionStart => '세션 시작';

  @override
  String get hookExisting => '일치하는 훅이 이미 있음';

  @override
  String get hookConflict => '기존 훅을 유지함';

  @override
  String get agentEnvironment => '환경 변수';

  @override
  String get noEnvironmentVariables => '저장된 변수가 없습니다';

  @override
  String get addVariable => '변수 추가';

  @override
  String get editVariable => '변수 편집';

  @override
  String get variableName => '변수 이름';

  @override
  String get variableValue => '값';

  @override
  String get showVariableValue => '값 표시';

  @override
  String get hideVariableValue => '값 숨기기';

  @override
  String get nativeVariableExists => '이미 설정됨';

  @override
  String get nativeVariableConflict => '기존 값 유지';

  @override
  String get memoryLibrary => '메모리';

  @override
  String get agentRules => '규칙';

  @override
  String get agentSkills => '스킬';

  @override
  String get importSkill => '스킬 가져오기';

  @override
  String get applySkills => '스킬 적용';

  @override
  String get noSkills => '가져온 스킬이 없습니다';

  @override
  String get editSkill => '스킬 할당 편집';

  @override
  String get skillSourceFolder => '로컬 폴더 또는 Git URL';

  @override
  String get checkSkillUpdate => '업데이트 확인';

  @override
  String get browseRepositorySkills => '소스에서 스킬 찾아보기';

  @override
  String get noRepositorySkills => '이 소스에서 추가로 가져올 스킬이 없습니다.';

  @override
  String get dismissSkillCandidate => '스킬 숨기기';

  @override
  String get skillUpToDate => '스킬 파일이 최신 상태입니다.';

  @override
  String get skillUpdateAvailable => '새 스킬 파일이 있습니다. 파일을 다시 가져와 적용하세요.';

  @override
  String get skillRemovedUpstream => '선택한 폴더에 SKILL.md가 더 이상 없습니다.';

  @override
  String get installedSkills => '설치된 스킬';

  @override
  String get adoptSkill => 'Crabforge에서 관리';

  @override
  String get adoptSkillHint =>
      'Crabforge가 파일의 복사본을 저장하고 이 폴더를 관리합니다. 할당을 해제하면 변경되지 않은 폴더가 제거될 수 있습니다.';

  @override
  String get mcpLibrary => 'MCP 라이브러리';

  @override
  String get assignMcpServer => '이 프로젝트에 할당';

  @override
  String get unassignMcpServer => '이 프로젝트에서 할당 해제';

  @override
  String get syncMcpLibrary => '할당 동기화';

  @override
  String get refreshSkill => '파일 다시 가져오기';

  @override
  String get projectMcp => '프로젝트 MCP';

  @override
  String get addMcpServer => 'MCP 서버 추가';

  @override
  String get editMcpServer => 'MCP 서버 편집';

  @override
  String get noMcpServers => '구성된 MCP 서버가 없습니다';

  @override
  String get mcpServerName => '서버 이름';

  @override
  String get mcpShared => 'MCP 라우터가 활성화되면 사용';

  @override
  String get mcpOnDemand => '도구가 10개를 초과하면 도구 검색을 지원하지 않는 클라이언트에서 필요할 때 로드';

  @override
  String get mcpSessionAgents =>
      '로컬 MCP 클라이언트가 선택한 에이전트의 대화 및 도구 출력을 검색하고 읽도록 허용';

  @override
  String get mcpKeepAlive => '유휴 상태에서도 서버 실행 유지';

  @override
  String get mcpIdle => '유휴 제한 시간(초)';

  @override
  String get mcpDisabledTools => '사용 중지할 도구(쉼표로 구분)';

  @override
  String get addRule => '규칙 추가';

  @override
  String get editRule => '규칙 편집';

  @override
  String get syncRules => '규칙 적용';

  @override
  String get noRules => '저장된 규칙이 없습니다';

  @override
  String get ruleName => '규칙 이름';

  @override
  String get ruleBody => 'Markdown 지침';

  @override
  String get rulePaths => '경로 패턴 (선택 사항, 줄마다 하나씩)';

  @override
  String get ruleRequired => '필수 입력 항목입니다.';

  @override
  String ruleStatus(String value) {
    String _temp0 = intl.Intl.selectLogic(value, {
      'applied': '적용됨',
      'pending': '대기 중',
      'removed': '삭제됨',
      'conflict': '기존 파일 유지됨',
      'other': '적용 실패',
    });
    return '$_temp0';
  }

  @override
  String get agentSessions => '로컬 세션';

  @override
  String get allAgents => '모든 에이전트';

  @override
  String get noAgentSessions => '로컬 세션을 찾을 수 없습니다';

  @override
  String unreadableSessions(int count) {
    return '읽을 수 없는 세션 파일($count개)';
  }

  @override
  String get copySessionId => '세션 ID 복사';

  @override
  String get sessionWorkingFolder => '작업 폴더';

  @override
  String get sessionProfileFolder => '프로필 폴더';

  @override
  String get distillTitle => '기억 추출';

  @override
  String get distillPreview =>
      '선택한 모델 경로로 보내기 전에 아래 사용자 메시지를 검토하세요. 새 기억은 검토 대기 상태로 저장됩니다.';

  @override
  String get distillSend => '모델에 보내기';

  @override
  String get distillEmpty => '새로운 기억 후보가 없습니다.';

  @override
  String get memorySourceQuote => '세션 인용문';

  @override
  String get agentInstructions => '사용자 지침';

  @override
  String get agentMemoryDigest => '사용자 메모리';

  @override
  String get agentMemoryDigestHelp =>
      '게시하면 전역 메모리와 이 에이전트의 메모리를 해당 에이전트의 사용자 지침에 기록합니다.';

  @override
  String get autoPublishAgentMemory => '매일 메모리 게시';

  @override
  String get autoPublishAgentMemoryHelp =>
      '게이트웨이가 실행되는 동안 이 파일의 활성 메모리 요약을 매일 갱신합니다.';

  @override
  String get agentMemoryDigestEmpty => '게시할 수 있는 활성 전역 또는 에이전트 메모리가 없습니다.';

  @override
  String get projectMemory => '프로젝트 메모리';

  @override
  String get publishMemory => '요약 게시';

  @override
  String get projectMemoryHelp =>
      '요약은 프로젝트 지침 파일에 저장됩니다. 파일에 접근할 수 있는 사람은 누구나 읽을 수 있습니다.';

  @override
  String get projectMemoryEmpty => '이 프로젝트에는 게시할 활성 메모리가 없습니다.';

  @override
  String get searchMemories => '메모리 검색';

  @override
  String get unreadableMemories => '읽을 수 없는 메모리 파일';

  @override
  String get noMemoriesFound => '일치하는 메모리가 없습니다';

  @override
  String get addMemory => '메모리 추가';

  @override
  String get editMemory => '메모리 편집';

  @override
  String get memoryScope => '적용 범위';

  @override
  String get memoryTags => '태그, 한 줄에 하나씩';

  @override
  String get memoryWhy => '이유(선택 사항)';

  @override
  String get memoryKindLabel => '유형';

  @override
  String get memoryStateLabel => '상태';

  @override
  String get pinMemory => '메모리 고정';

  @override
  String memoryKind(String value) {
    String _temp0 = intl.Intl.selectLogic(value, {
      'profile': '프로필',
      'preference': '선호',
      'rule': '규칙',
      'reference': '참조',
      'fact': '사실',
      'procedure': '절차',
      'episode': '사건',
      'other': '유형',
    });
    return '$_temp0';
  }

  @override
  String memoryState(String value) {
    String _temp0 = intl.Intl.selectLogic(value, {
      'active': '활성',
      'candidate': '검토 대기',
      'archived': '보관됨',
      'superseded': '대체됨',
      'other': '모든 상태',
    });
    return '$_temp0';
  }

  @override
  String get projectInstructions => '프로젝트 지침';

  @override
  String get projectFolder => '프로젝트 폴더';

  @override
  String get openProject => '프로젝트 열기';

  @override
  String get restoreInstructions => '이전 버전 복원';

  @override
  String get relayFallback => '직접 연결 실패 시 사용할 릴레이 회로 주소(선택 사항)';

  @override
  String get listView => '목록 보기';

  @override
  String get gridView => '격자 보기';

  @override
  String get gatewayProtocol => '게이트웨이 프로토콜';

  @override
  String get nativeModelProtocol => '각 모델의 기본 프로토콜 사용';

  @override
  String get roleModels => '역할별 모델';

  @override
  String get roleModelId => '모델 ID';

  @override
  String get resetRole => '역할 초기화';

  @override
  String get syncModelCatalog => '모델 목록 동기화';

  @override
  String get thinkingLevels => '추론 수준';

  @override
  String get sessionThinking => '세션 추론 수준';

  @override
  String get mcpVision => 'MCP 이미지 인식';

  @override
  String get mcpWebSearch => '웹 검색 및 페이지 읽기';

  @override
  String get mcpWebSearchHelp =>
      'MCP 라우터가 꺼져 있어도 Codex에서 검색할 수 있습니다. 라우터를 켜면 MCP를 통해 두 도구를 모두 사용할 수 있습니다.';

  @override
  String get mcpSearchCount => '기본 검색 결과 수';

  @override
  String get mcpMergeSearch => '검색 결과 병합…';

  @override
  String get mcpFallbackSearch => '대체 서비스 추가…';

  @override
  String get searchFallbackHelp =>
      '대체 서비스를 순서대로 시도합니다. 기본 서비스의 할당량이나 크레딧이 소진되거나 요청 속도 제한에 도달하고 모든 대체 서비스가 실패하면 게이트웨이가 허용된 다른 제공업체를 최대 두 곳까지 시도할 수 있습니다.';

  @override
  String get searchApiPlan => '추가 검색 API';

  @override
  String get searchApiFirst => '검색 API 먼저 사용';

  @override
  String get codexManagedSearch => 'Codex에 게이트웨이 검색 사용';

  @override
  String get codexManagedSearchHelp =>
      '릴레이가 검색을 지원해도 실시간 검색에는 이 계획을 우선 사용합니다. 고정 계정과 캐시 또는 인덱스 검색은 기존 경로를 유지합니다.';

  @override
  String get codexWebRunKeep => '프로필 설정 유지';

  @override
  String get codexWebRunLive => '실시간 검색';

  @override
  String get codexWebRunCached => '캐시만 사용';

  @override
  String get codexWebRunHelp =>
      '새 프로필에서는 검색이 꺼져 있습니다. 실시간 검색은 게이트웨이를 사용합니다. 캐시 검색에는 호환되는 릴레이가 필요합니다.';

  @override
  String get searchApiOrderHelp =>
      '첫 번째 방법이 실패하면 게이트웨이가 다른 쪽으로 쿼리를 보냅니다. 검색이 완료됐지만 일치하는 결과가 없으면 쿼리가 종료됩니다.';

  @override
  String get mcpOptionalKey => '선택 사항';

  @override
  String get mcpKeySelection => 'API 키 선택 방식';

  @override
  String get mcpRotateKeys => '키 번갈아 사용';

  @override
  String get mcpOrderedKeys => '키를 목록 순서대로 사용';

  @override
  String get thinkingAuto => '자동';

  @override
  String get thinkingMinimal => '최소';

  @override
  String get thinkingLow => '낮음';

  @override
  String get thinkingMedium => '중간';

  @override
  String get thinkingHigh => '높음';

  @override
  String get thinkingExtraHigh => '매우 높음';

  @override
  String get thinkingMax => '최대';

  @override
  String get ompProfile => 'Oh My Pi 프로필';

  @override
  String get advisorSettings => '자문 설정';

  @override
  String get advisorReview => '검토 시점';

  @override
  String get advisorWait => '대기를 시작할 미완료 검토 수';

  @override
  String get advisorWake => '실행을 재개할 최소 심각도';

  @override
  String get inheritSetting => '기본값 사용';

  @override
  String get everyTurn => '매 턴마다';

  @override
  String get runEnd => '실행 종료 시';

  @override
  String get allReviews => '모든 검토가 끝날 때까지 대기';

  @override
  String get minorNote => '사소한 문제';

  @override
  String get concernNote => '우려 사항';

  @override
  String get blockerNote => '진행을 막는 문제';

  @override
  String get memberPatterns => '모델 패턴 (한 줄에 하나씩)';

  @override
  String get automaticDistillation => '자동 기억 추출';

  @override
  String get automaticDistillationHelp =>
      '게이트웨이가 실행되는 동안 Crabforge는 비활성 세션의 사용자 메시지를 선택한 모델 경로로 보냅니다. 추출된 후보는 기억 라이브러리에서 검토하세요.';

  @override
  String get distillationEnabled => '사용';

  @override
  String get distillationLookback => '조회할 과거 일수';

  @override
  String get allSessions => '목록의 모든 세션';

  @override
  String get distillationRun => '지금 읽기';

  @override
  String distillationStarted(String date, String time) {
    return '최근 실행 시작 시간 $date $time';
  }

  @override
  String distillationSummary(String attempted, String read, String proposed) {
    return '시도 $attempted회 · 읽은 세션 $read개 · 새 후보 $proposed개';
  }

  @override
  String get reviewMemoryCandidates => '메모리 후보 검토';

  @override
  String get pluginBundles => '공유 플러그인 라이브러리';

  @override
  String get piProjectPackages => 'Pi 프로젝트 패키지';

  @override
  String get claudeProjectPackages => 'Claude Code 프로젝트 플러그인';

  @override
  String get codexProjectPackages => 'Codex 프로젝트 플러그인';

  @override
  String get antigravityProjectPackages => 'Antigravity 프로젝트 플러그인';

  @override
  String get workspacePluginConfirm =>
      '이 신뢰할 수 있는 프로젝트를 열면 클라이언트가 검토한 플러그인의 코드를 실행할 수 있습니다.';

  @override
  String get claudePackageConfirm =>
      'Claude Code가 이 프로젝트에 검토한 플러그인을 설치합니다. 프로젝트를 열면 Claude Code가 플러그인 훅을 실행할 수 있습니다.';

  @override
  String get piPackageConfirm => '신뢰하는 프로젝트를 열면 Pi가 패키지의 확장을 실행할 수 있습니다.';

  @override
  String get piExportAssignments => '할당 내보내기';

  @override
  String get piApplyAssignments => '할당 적용';

  @override
  String get piAssignmentsTooLarge => '할당 파일이 1 MiB를 초과합니다.';

  @override
  String piPackageStatus(String status) {
    String _temp0 = intl.Intl.selectLogic(status, {
      'available': '할당 가능',
      'applied': '할당됨',
      'pending': '동기화 가능',
      'detached': '라이브러리에서 제거된 패키지',
      'conflict': '기존 항목 유지',
      'other': '',
    });
    return '$_temp0';
  }

  @override
  String get importPluginBundle => '플러그인 번들 가져오기';

  @override
  String get previewPluginBundle => '번들 미리 보기';

  @override
  String get pluginBundleSource => '플러그인 폴더, 매니페스트 또는 Git URL';

  @override
  String get noPluginBundles => '저장된 플러그인 번들이 없습니다.';

  @override
  String get otherPluginEntries => '기타 매니페스트 항목';

  @override
  String get noBundleResources => '이 파일에 리소스가 없습니다.';

  @override
  String get copyBundleResource => '라이브러리에 복사';

  @override
  String get bundleResourceCopied => '라이브러리에 복사됨';

  @override
  String get openPluginArchive => 'TAR 아카이브 열기';

  @override
  String get exportPluginArchive => '플러그인 아카이브 내보내기';

  @override
  String get pluginArchiveSaved => '플러그인 아카이브 저장됨';

  @override
  String get pluginCatalog => '플러그인 찾아보기';

  @override
  String get noAvailablePlugins => '이 마켓플레이스에 설치할 수 있는 플러그인이 없습니다.';

  @override
  String get exportPluginSettings => '플러그인 설정 내보내기';

  @override
  String get importPluginSettings => '플러그인 설정 가져오기';

  @override
  String get claudePlugins => 'Claude Code 플러그인';

  @override
  String get pluginMarketplaces => '마켓플레이스';

  @override
  String get addPluginMarketplace => '마켓플레이스 추가';

  @override
  String get pluginSource => '마켓플레이스 경로 또는 URL';

  @override
  String get installPlugin => '플러그인 설치';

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
  String get updatePlugin => '플러그인 업데이트';

  @override
  String get enablePlugin => '플러그인 사용';

  @override
  String get disablePlugin => '플러그인 사용 중지';

  @override
  String get pluginEnabled => '사용 중';

  @override
  String get noClaudePlugins => '이 범위에 설치된 Claude Code 플러그인이 없습니다.';

  @override
  String get shareGroup => '공유할 그룹 복사';

  @override
  String get groupCopied => '그룹을 클립보드에 복사했습니다';

  @override
  String get importGroup => '그룹 가져오기';

  @override
  String get sharedGroupText => '공유된 그룹 텍스트';

  @override
  String get replaceGroup => '같은 ID의 기존 그룹 교체';

  @override
  String get missingMembers => '사용할 수 없는 구성원';

  @override
  String get replacedMembers => '교체된 구성원';

  @override
  String routeSession(String id) {
    return '세션 $id';
  }

  @override
  String get enableGroup => '그룹 사용';

  @override
  String get disableGroup => '그룹 사용 중지';

  @override
  String get listGroupModels => '클라이언트 모델 목록에 그룹 구성원 모델 표시';

  @override
  String get copyGroup => '그룹 복제';

  @override
  String get groupNote => '그룹 메모(선택 사항)';

  @override
  String get firstContentSeconds => '첫 콘텐츠 대기 시간(초)';

  @override
  String get groupFirstContentHelp => '0은 상위 설정을 따르고, -1은 멤버의 응답을 기다립니다.';

  @override
  String get defaultFirstContentHelp =>
      '라우팅 그룹의 기본값입니다. 0 또는 -1이면 각 멤버의 응답을 기다립니다.';

  @override
  String get invalidFirstContent => '-1에서 2147483647 사이의 정수를 입력하세요.';

  @override
  String get groupPatienceSeconds => '재시도 제한 시간(초)';

  @override
  String get groupPatienceHelp => '0은 설정을 상속하고, -1은 재시도를 끕니다.';

  @override
  String get groupRoutingRules => '라우팅 규칙(JSON)';

  @override
  String get invalidGroupRoutingRules =>
      '규칙의 JSON 배열 또는 rules 배열이 있는 JSON 객체를 입력하세요.';

  @override
  String get classifyTimeoutSeconds => '분류기 제한 시간(초)';

  @override
  String get classifyTimeoutHelp => '1~60초를 입력하세요. 0은 기본값인 15초를 적용합니다.';

  @override
  String get defaultGroupPatienceHelp => '0은 60초를 적용하고, -1은 재시도를 끕니다.';

  @override
  String get invalidGroupPatience => '-1에서 240 사이의 정수를 입력하세요.';

  @override
  String get enableMember => '멤버 활성화';

  @override
  String get disableMember => '멤버 비활성화';

  @override
  String get manualRouting => '수동 선택';

  @override
  String get selectMember => '이 멤버 선택';

  @override
  String get providerCatalogs => 'models.dev 카탈로그 ID(선택 사항)';

  @override
  String get anthropicAuthHeader => 'Anthropic API 키 헤더';

  @override
  String get deepseekNativeFetch => '웹 검색 중 DeepSeek Flash가 페이지를 열도록 허용';

  @override
  String get providerSearches => '이 제공업체는 Messages 또는 Responses에서 웹 검색을 지원합니다';

  @override
  String get automaticAuthHeader => '자동 선택';

  @override
  String get autoGroups => '여러 공급자의 동일한 모델을 그룹으로 묶기';

  @override
  String get restoreGroup => '그룹 복원';

  @override
  String get vertexProject => 'Vertex AI 프로젝트 설정';

  @override
  String get cloudProjectId => 'Google Cloud 프로젝트 ID';

  @override
  String get vertexLocation => 'Vertex AI 리전';

  @override
  String get googleCredentials => 'ADC 파일(선택 사항)';

  @override
  String get impersonateAccount => '가장할 서비스 계정(선택 사항)';

  @override
  String get models => '모델';

  @override
  String get modelCopied => '모델 ID를 복사했습니다';

  @override
  String get noModelsFound => '일치하는 모델이 없습니다';

  @override
  String get routingStrategy => '라우팅 방식';

  @override
  String get listedOrder => '목록 순서';

  @override
  String get weightedOrder => '가중 라운드 로빈';

  @override
  String get quotaSoonest => '할당량 초기화가 빠른 순';

  @override
  String get quotaLeastUsed => '사용률이 낮은 순';

  @override
  String get quotaPace => '시간당 주간 잔여 할당량 순';

  @override
  String get quotaPaceDrain => '만료 예정 할당량을 계정별로 소진';

  @override
  String get routeReceiving => '응답 수신 중';

  @override
  String get routeFirstToken => '첫 토큰';

  @override
  String get routeQueued => '대기 시간';

  @override
  String get routeTierAsked => '요청한 서비스 등급';

  @override
  String get routeTierSent => '전송한 서비스 등급';

  @override
  String get sentModel => '공급자에 전송한 모델';

  @override
  String get listedModelId => '카탈로그 모델 ID';

  @override
  String get modelApi => '공급자 API';

  @override
  String get modelSpeed => '서비스 등급';

  @override
  String get inheritTier => '서비스 등급 상속';

  @override
  String get offerFast => '클라이언트에 Fast 옵션 제공';

  @override
  String get offerFastHelp =>
      'Fast를 지원하지만 카탈로그에 표시하지 않는 중계 서비스에 사용합니다. 기본 등급은 유지됩니다.';

  @override
  String get clientSpeeds => '클라이언트별 설정';

  @override
  String get memberSpeeds => '멤버별 설정';

  @override
  String get tierUnavailable => '이 API에서는 사용할 수 없습니다';

  @override
  String get listedModelIdHelp =>
      '클라이언트와 라우팅 그룹에서 이 ID를 사용합니다. 비우면 공급자의 원래 ID로 돌아갑니다.';

  @override
  String get sentModelHelp =>
      '*는 카탈로그의 모델 ID를 나타냅니다. 비워 두면 기본값을 상속합니다. Chat, Responses, Messages 및 토큰 수 계산에 적용됩니다.';

  @override
  String get usageCredits => '사용한 크레딧';

  @override
  String get usageWebSearches => '웹 검색 횟수';

  @override
  String get usagePageReads => '페이지 읽기 횟수';

  @override
  String get creditRate => '요청당 크레딧';

  @override
  String get routeTierServed => '보고된 서비스 등급';

  @override
  String get routeUpstreamStop => '공급자 중단 사유';

  @override
  String get routeCheap => '설정 가격이 낮은 순';

  @override
  String get keyRoutingFollow => '그룹 전략 사용';

  @override
  String get quotaDrain => '계정별 할당량을 순서대로 소진';

  @override
  String get routeFree => '무료 모델 우선, 이후 목록 순서';

  @override
  String get routeExpiring => '만료가 임박한 무료 할당량 우선, 이후 초기화 순';

  @override
  String get routeFreeCheap => '만료가 임박한 무료 할당량 우선, 이후 최저가 순';

  @override
  String get routeSmall => '요청이 들어가는 가장 작은 컨텍스트';

  @override
  String get routeFast => '최근 스트리밍이 빠른 순';

  @override
  String get accountFirst => '계정 목록 맨 위로 이동';

  @override
  String get accountCap => '할당량 사용 상한';

  @override
  String get accountExcluded => '제외할 모델 ID를 한 줄에 하나씩 입력';

  @override
  String get accountPool => '플러그인의 모든 계정에 적용되는 설정';

  @override
  String get accountAffinity => '세션 계정 유지';

  @override
  String get accountPrefer => '마지막 계정 우선';

  @override
  String get accountSession => '새 세션 분산';

  @override
  String get accountStrict => '같은 계정만 사용하거나 오류 반환';

  @override
  String get reportedTokens => '보고된 토큰';

  @override
  String get modelProfiles => '클라이언트 모델 프로필';

  @override
  String get modelProfileName => '프로필 이름';

  @override
  String get modelProfileHelp =>
      '클라이언트별로 목록을 선택하세요. 지원되는 경우 첫 모델이 기본값이 됩니다. 프로필을 적용하면 선택한 클라이언트의 설정 파일이 업데이트됩니다.';

  @override
  String get applyModelProfile => '프로필 적용';

  @override
  String get tokenInput => '입력';

  @override
  String get tokenOutput => '출력';

  @override
  String get tokenCache => '캐시 읽기 / 쓰기';

  @override
  String get tokenRates => '백만 토큰당 가격(USD)';

  @override
  String get modelLimits => '모델 설정';

  @override
  String get contextWindow => '컨텍스트 창';

  @override
  String get outputLimit => '최대 출력 토큰 수';

  @override
  String get limitHelp => '128k 또는 1m과 같이 토큰 수를 입력하세요. 비워 두면 기본값을 상속합니다.';

  @override
  String get invalidLimit => '1~4,294,967,295 사이의 토큰 수를 입력하세요.';

  @override
  String get usageAlias => '사용량 집계 별칭';

  @override
  String get usageAliasHelp =>
      '각 제공업체에서 이 모델 ID로 사용량을 집계합니다. 각 요청의 요금은 그대로 유지됩니다. 별칭을 지우려면 필드를 비우세요.';

  @override
  String get largestWindow => '멤버 중 가장 큰 창';

  @override
  String get smallestWindow => '멤버 중 가장 작은 창';

  @override
  String get fixedWindow => '사용자 지정 창';

  @override
  String get compactAt => '자동 압축 기준(토큰)';

  @override
  String get longConversations => '긴 대화';

  @override
  String get compactHelp =>
      '모델, 제공업체 및 그룹별 기준이 우선합니다. 공통 정책이 자동이면 Grok Build는 자체 기본값을 사용합니다. 파일을 업데이트하려면 프로필을 다시 적용하세요.';

  @override
  String get compactPolicy => '자동 압축 정책';

  @override
  String get sharedPolicy => '공통 정책';

  @override
  String get compactPercent => '압축을 시작할 창 사용률(%)';

  @override
  String get percentRange => '1부터 100까지의 정수를 입력하세요.';

  @override
  String get defaultWindow => '카탈로그 기본 창';

  @override
  String get fullWindow => '사용 가능한 최대 창';

  @override
  String get clientWindows => '클라이언트별 컨텍스트 창';

  @override
  String get clientWindowsHelp =>
      '각 클라이언트에 표시할 창을 설정하세요. 비워 두면 기본값을 상속합니다. 파일을 업데이트하려면 저장한 프로필을 다시 적용하세요.';

  @override
  String get catalogRates => '카탈로그 단가';

  @override
  String get otelExport => 'OTLP 내보내기';

  @override
  String get gatewayKeys => '게이트웨이 키';

  @override
  String get keyAdd => '키 추가';

  @override
  String get keyGroups => '계정 그룹';

  @override
  String get keyGroupExport => '암호화된 백업 내보내기';

  @override
  String get keyGroupImport => '암호화된 백업 가져오기';

  @override
  String get keyGroupSync => '계정 그룹 동기화';

  @override
  String get keyGroupLocal => '이 기기의 변경 사항';

  @override
  String get keyGroupRemote => '원격 저장소의 변경 사항';

  @override
  String get keyGroupUnchanged => '변경 사항 없음';

  @override
  String routeServedModel(String model) {
    return '보고된 모델 $model';
  }

  @override
  String get keyAddGroup => '계정 그룹 추가';

  @override
  String get keyShareQuotas => '로컬 할당량 조회 허용';

  @override
  String get keyShareMemory => 'MCP를 통한 공유 메모리 읽기 및 쓰기 허용';

  @override
  String get keyChatOnly => '목록에 채팅 모델만 표시';

  @override
  String get shareLan => '로컬 네트워크에서 공유';

  @override
  String get keyAdmin => '게이트웨이 관리 권한';

  @override
  String get keyAdminLocal => '이 컴퓨터만';

  @override
  String get keyAdminAny => '이 컴퓨터 및 공유 네트워크';

  @override
  String get keyAdminHelp => '관리자는 키 발급, 예산 변경, 라우팅 및 계정 그룹 편집을 할 수 있습니다.';

  @override
  String get keyReadOnly => '읽기 전용';

  @override
  String get keyReadOnlyHelp =>
      '사용량, 한도, 허용된 할당량과 요청 상태만 조회할 수 있습니다. 켜면 관리 및 키 발급 권한이 삭제됩니다.';

  @override
  String get keyFollow => '게이트웨이 설정 사용';

  @override
  String get keyServiceTier => 'OpenAI 서비스 등급';

  @override
  String get keyTierFollow => '요청한 등급 사용';

  @override
  String get keyTierStandard => '표준';

  @override
  String get keyAliases => '모델 별칭';

  @override
  String get keyAliasesHelp =>
      '이 키에 사용할 모델이나 그룹의 이름을 지정합니다. 권한과 예산은 원래 대상에 계속 적용됩니다.';

  @override
  String get keyAliasAdd => '별칭을 지정할 모델 또는 그룹 선택';

  @override
  String get keyAliasName => '클라이언트에 표시되는 이름';

  @override
  String get keyAliasInvalid => '허용된 대상과 공백이나 패턴이 없는 120바이트 이하의 고유한 이름을 선택하세요.';

  @override
  String get keyConcurrency => '동시 요청 수';

  @override
  String get providerLimits => '요청 한도';

  @override
  String get providerLimitsHelp =>
      '각 계정 또는 API 키의 한도는 모든 모델에 공통으로 적용됩니다. 비워 두면 플러그인에서 제공하는 기본값이 적용됩니다. 0을 입력하면 한도가 해제됩니다.';

  @override
  String get providerRpm => '분당 요청 수';

  @override
  String get providerActiveAccounts => '동시 사용 계정 수';

  @override
  String get providerQueueSize => '대기 요청 수';

  @override
  String get providerQueueWait => '최대 대기 시간(초)';

  @override
  String get providerOverridesHelp =>
      '계정 또는 키별 동시 요청 수를 설정합니다. 비워 두면 공급자 한도를 따르고 0을 입력하면 한도가 해제됩니다.';

  @override
  String get keyConcurrencyHelp =>
      '1~1,000을 입력하세요. 비워 두면 제한이 없습니다. 한도에 도달하면 응답이 끝날 때까지 추가 요청이 순서대로 대기합니다.';

  @override
  String get keySessions => '활성 대화 수';

  @override
  String get keySessionsHelp =>
      '1~1,000을 입력하세요. 비워 두면 제한이 없습니다. 한도에 도달해도 기존 대화는 계속할 수 있습니다. 30분 동안 활동이 없으면 자리가 비워집니다.';

  @override
  String get keyTemporary => '임시 키';

  @override
  String get keyMinutes => '유효 기간(1~43,200분)';

  @override
  String get keyExpiry => '만료 시각';

  @override
  String get keyParent => '발급 키';

  @override
  String get keyIssuer => '임시 키 발급 허용';

  @override
  String get keyIssuerHelp =>
      '임시 키는 발급 키의 권한을 상속하고 예산을 공유합니다. 추가 한도는 각 키에 개별적으로 적용됩니다.';

  @override
  String get shareLanHelp =>
      '모든 인터페이스에서 HTTP 요청을 받습니다. 원격 클라이언트에는 이름이 지정된 게이트웨이 키가 필요합니다.';

  @override
  String get allowedIps => '허용할 IP 또는 CIDR 범위, 한 줄에 하나씩 (비우면 모두 허용)';

  @override
  String get keyExclude => '다음 선택 항목 제외';

  @override
  String get keyNoModels => '모든 모델 차단';

  @override
  String get keyNoMcp => '모든 MCP 서버 차단';

  @override
  String get mcpRouterHelp =>
      '인증된 클라이언트는 로컬 명령을 포함한 라이브러리 도구를 실행할 수 있습니다. 키별로 접근을 제한하세요. 저장하면 지원되는 프로젝트 설정이 자동으로 업데이트됩니다. 라우팅에는 고정 포트가 필요합니다.';

  @override
  String get keyLimits => '사용량 한도';

  @override
  String get keyResetLimit => '사용량 초기화';

  @override
  String get keyAddLimit => '한도 추가';

  @override
  String keyReserved(String amount) {
    return '예약됨 $amount';
  }

  @override
  String get keyAccountWindow => '계정 할당량 기간';

  @override
  String get keyCustom => '기존 클라이언트 키(선택 사항)';

  @override
  String get keyCustomHelp =>
      '새 키를 생성하려면 비워 두세요. 공백과 sk-forge- 접두사 없이 인쇄 가능한 ASCII 문자 8~256개를 사용하세요.';

  @override
  String get keyCountCache => '캐시 읽기 포함';

  @override
  String get keyPeriodHelp =>
      '기간을 선택하거나 시간(5h) 또는 일수(10d)를 입력하세요. 토큰과 비용 한도를 각각 또는 함께 설정할 수 있습니다. 모든 한도가 동시에 적용됩니다.';

  @override
  String get keyRename => '이름 변경';

  @override
  String get rotateKey => '키 교체';

  @override
  String get rotateKeyHelp => '기존 키는 새 요청에 사용할 수 없게 됩니다.';

  @override
  String get keyAccounts => '허용된 계정';

  @override
  String get keyAll => '제한 없음';

  @override
  String get keyOnce => '키는 한 번만 표시됩니다. 지금 복사하세요.';

  @override
  String get keyScopeHelp =>
      '빈 목록은 모두 허용합니다. 그룹을 선택하면 해당 그룹을 통한 접근만 허용합니다. 계정 제한은 대체 경로에도 적용됩니다.';

  @override
  String get otelHelp =>
      '요청 시간, 모델 및 공급자 ID, 클라이언트 유형, 상태, 토큰 수와 예상 비용을 수집기로 보냅니다. 프롬프트, 응답, 세션 ID 및 계정 이름은 기기에 남습니다.';

  @override
  String get otelEndpoint => '수집기 기본 URL';

  @override
  String get otelInvalid => '인증 정보, 쿼리 또는 프래그먼트가 없는 HTTP 또는 HTTPS URL을 입력하세요.';

  @override
  String get otelMetrics => '지연 시간 및 토큰 히스토그램 내보내기';

  @override
  String get otelFailures => '완료되지 않은 OTLP 내보내기';

  @override
  String get cacheReadPrice => '캐시 읽기';

  @override
  String get cacheWritePrice => '캐시 쓰기';

  @override
  String get cacheWriteHour => '캐시 쓰기(1시간)';

  @override
  String get contextRate => '긴 컨텍스트 요금';

  @override
  String get contextAbove => '입력 토큰 수 초과 기준';

  @override
  String get invalidPriceThreshold => '다른 구간에서 사용하지 않은 양의 정수를 입력하세요.';

  @override
  String get priceStart => '시작 시간';

  @override
  String get priceEnd => '종료 시간';

  @override
  String get priceMultiplier => '요금 배율';

  @override
  String get priceWindow => '시간대별 요금(UTC)';

  @override
  String get priceWindowHelp =>
      '처음 일치하는 시간대의 배율을 공급자 요금에 곱합니다. 요일이나 모델을 비우면 모두 포함합니다. 자정을 넘기면 시작일을 기준으로 합니다.';

  @override
  String get tokenReasoning => '추론';

  @override
  String get estimatedCost => '예상 비용';

  @override
  String get usageBreakdown => '사용량 세부 정보';

  @override
  String get bySession => '세션별';

  @override
  String get byAccount => '공급자 및 계정별';

  @override
  String get byModel => '모델별';

  @override
  String get contextUsed => '컨텍스트 사용량';

  @override
  String get affinityDefault => '공급자 설정 사용';

  @override
  String get affinityTurn => '한 턴 동안 경로 유지';

  @override
  String get affinityStrict => '경로 유지 또는 오류 반환';

  @override
  String get usageHistory => '로컬 사용 기록';

  @override
  String get usageHistoryHelp =>
      '요청 메타데이터와 토큰 수를 30일간 저장합니다. 세션 ID는 해시로 저장됩니다.';

  @override
  String usageDays(int days) {
    return '최근 $days일';
  }

  @override
  String usageCounts(int requests, int retried, int failed, int cancelled) {
    return '요청 $requests건 · 재시도 성공 $retried건 · 실패 $failed건 · 취소 $cancelled건';
  }

  @override
  String get usageIncomplete => '누락되었거나 읽을 수 없는 기록';

  @override
  String get usageOther => '기타 항목';

  @override
  String routeBodyError(String kind) {
    String _temp0 = intl.Intl.selectLogic(kind, {
      'cancelled': '응답 취소됨',
      'incomplete': '불완전한 응답',
      'other': '응답 실패',
    });
    return '$_temp0';
  }

  @override
  String get byProviderKey => '공급자 키별';

  @override
  String get byDay => '날짜별';

  @override
  String get restoreRedactions => '응답과 도구 인수에서 마스킹된 값 복원';

  @override
  String get memberWeight => '구성원 가중치';

  @override
  String get invalidWeight => '1에서 1000 사이의 정수를 입력하세요.';

  @override
  String get providers => '공급자';

  @override
  String get routes => '라우트';

  @override
  String get groups => '라우트 그룹';

  @override
  String get gateway => '게이트웨이';

  @override
  String get language => '언어';

  @override
  String get systemLanguage => '시스템 언어';

  @override
  String confirmRemove(String value) {
    return '$value을(를) 삭제할까요?';
  }

  @override
  String get cancel => '취소';

  @override
  String get remove => '삭제';

  @override
  String get save => '저장';

  @override
  String get webLogin => '웹 로그인';

  @override
  String get antigravityPlugin => 'Antigravity plugin';

  @override
  String get webSignOut => '로그아웃';

  @override
  String get webSwitchAccount => '계정 전환';

  @override
  String get loginHelp => 'Chrome에서 로그인한 뒤 여기에서 로그인을 확인하세요.';

  @override
  String get doubaoLoginHelp =>
      'Chrome에서 Doubao에 로그인한 뒤 여기에서 확인하세요. Chrome 세션은 백그라운드에서 계속 실행됩니다.';

  @override
  String get doubaoLoginVerified =>
      'Doubao 로그인을 확인했습니다. Chrome 세션이 백그라운드에서 실행 중입니다.';

  @override
  String get closeLogin => '로그인 확인';

  @override
  String get webLoginVerified => '웹 로그인이 확인되었습니다';

  @override
  String webLoginCatalogWarning(String reason) {
    return '로그인이 확인되었습니다. 모델 목록을 갱신하지 못했습니다: $reason';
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
  String get duplicateGroup => '이미 사용 중인 그룹 ID입니다.';

  @override
  String get addProvider => '공급자 추가';

  @override
  String get newGroup => '새 그룹';

  @override
  String get routingTemplates => '라우팅 템플릿';

  @override
  String get templateHelp =>
      '멤버, 전략, 규칙 또는 분류기를 수정할 때까지 카탈로그 변경 사항이 그룹에 자동으로 반영됩니다.';

  @override
  String get templateName => '그룹 이름(선택 사항)';

  @override
  String get templateClassifier => '분류기';

  @override
  String get templateSmart => '작업 난이도에 따라 선택';

  @override
  String get templateThrifty => '저비용 모델을 우선 사용하고 추론 강도가 높으면 전환';

  @override
  String get templateSteady => '실패 시 다른 제공업체로 전환';

  @override
  String get templatePlan => '구독 및 토큰 요금제 우선 사용';

  @override
  String get templateFast => '가장 빠른 제공업체 우선 사용';

  @override
  String get templateEven => '동일한 모델의 제공업체를 순환 사용';

  @override
  String get templateNeedsProviders => '제공업체 두 곳 이상의 채팅 모델을 추가하세요.';

  @override
  String get templateNeedsCheap => '더 저렴한 채팅 모델을 추가하세요.';

  @override
  String get templateNeedsPlan => '구독 또는 토큰 요금제를 추가하세요.';

  @override
  String get templateNeedsClassifier => '분류를 지원하는 모델을 추가하세요.';

  @override
  String get stopToEdit => '설정을 편집하려면 게이트웨이를 중지하세요.';

  @override
  String get reload => '다시 불러오기';

  @override
  String get reloadConfig => '설정 다시 불러오기';

  @override
  String providerCount(int count) {
    return '공급자 $count개';
  }

  @override
  String presetCount(int count) {
    return 'API 프리셋 $count개 중에서 선택하거나 기본 URL을 입력하세요.';
  }

  @override
  String get providerHelp => '클라이언트 요청을 받으려면 업스트림 URL과 모델 ID를 추가하세요.';

  @override
  String get removeProvider => '공급자 삭제';

  @override
  String get webProviders => '브라우저 프록시';

  @override
  String get webHelp =>
      'Chrome과 호환되는 ChromeDriver를 설치하세요. 사이트를 추가하고 로그인을 확인한 뒤 게이트웨이에서 기본 URL과 키를 복사하세요.';

  @override
  String get webPendingAuthorization =>
      'Doubao, Qwen, Tencent Yuanbao의 웹 버전을 연동하려면 각 제공업체의 승인이 필요합니다.';

  @override
  String get doubaoBrand => 'Doubao';

  @override
  String get qwenBrand => 'Qwen';

  @override
  String get yuanbaoBrand => 'Tencent Yuanbao';

  @override
  String openOfficialWebSite(String site) {
    return '$site 웹사이트 열기';
  }

  @override
  String get webApiBase => '브라우저 프록시 기본 URL';

  @override
  String get copyWebApiBase => '브라우저 프록시 기본 URL 복사';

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
    return '$value 웹';
  }

  @override
  String get groupNeedsProvider => '라우트 그룹을 만들려면 먼저 공급자와 모델을 추가하세요.';

  @override
  String get groupHelp => '우선순위에 따라 추가하세요. 요청 제한이나 서버 오류가 발생하면 다음 구성원을 시도합니다.';

  @override
  String get removeGroup => '그룹 삭제';

  @override
  String recentAttempts(int count) {
    return '최근 업스트림 시도 $count회';
  }

  @override
  String get historyLimit => '현재 게이트웨이 프로세스 · 최근 128회';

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
  String get waiting => '클라이언트 요청을 기다리는 중입니다.';

  @override
  String get historyHelp => '라우트 기록을 보려면 게이트웨이를 시작하세요.';

  @override
  String get running => '게이트웨이 실행 중';

  @override
  String get stopped => '게이트웨이 중지됨';

  @override
  String get stop => '게이트웨이 중지';

  @override
  String get start => '게이트웨이 시작';

  @override
  String get keyCopied => '게이트웨이 키 복사됨';

  @override
  String get copyKey => '클라이언트 키 복사';

  @override
  String get networkSettings => '네트워크 설정';

  @override
  String get browserOrigins => '허용할 브라우저 출처 (한 줄에 하나씩)';

  @override
  String get localPeer => '로컬 피어 ID';

  @override
  String get copyPeer => '피어 ID 복사';

  @override
  String get peerCopied => '피어 ID 복사됨';

  @override
  String get listenAddress => '수신 주소';

  @override
  String get disabled => '비활성화';

  @override
  String get trustedPeers => '신뢰하는 피어';

  @override
  String get clients => '클라이언트 연결';

  @override
  String get clientPicker => '클라이언트';

  @override
  String get clientAddressPending => '게이트웨이를 시작하면 이 클라이언트의 주소가 표시됩니다.';

  @override
  String get clientSettings => '클라이언트 설정';

  @override
  String get clientResources => '로컬 리소스';

  @override
  String get supportedClients => '클라이언트 목록';

  @override
  String get noProviderModels => '구성된 모델 없음';

  @override
  String get noMatchingAttempts => '검색 조건에 맞는 요청이 없습니다.';

  @override
  String get agentRoot => '에이전트 API 루트 URL';

  @override
  String get copyRoot => '루트 URL 복사';

  @override
  String get rootCopied => '루트 URL 복사됨';

  @override
  String get agentHelp =>
      'Chat Completions 및 Responses 클라이언트는 뒤에 /v1을 붙이세요. 선택한 에이전트가 라우트 기록에 표시됩니다.';

  @override
  String get tunnel => '원격 게이트웨이 터널';

  @override
  String get disconnected => '연결 끊김';

  @override
  String get connect => '연결';

  @override
  String get disconnect => '연결 해제';

  @override
  String get apiBase => 'API 기본 URL';

  @override
  String get copyBase => '기본 URL 복사';

  @override
  String get baseCopied => 'API 기본 URL 복사됨';

  @override
  String get changed => '공급자 설정이 변경되었습니다. 모델을 다시 불러오세요.';

  @override
  String get catalogRefreshInterval => '모델 목록 새로고침 간격';

  @override
  String get catalogAutoInclude => '이 규칙과 일치하는 모델 자동 추가';

  @override
  String modelsRead(int count) {
    return '모델 $count개를 불러왔습니다. 저장하기 전에 편집할 수 있습니다.';
  }

  @override
  String get presetLoaded => '프리셋 모델을 불러왔습니다. 계정 권한에 맞게 수정하세요.';

  @override
  String get editProvider => '공급자 편집';

  @override
  String get searchPresets => '이름으로 프리셋 검색';

  @override
  String get providerId => '공급자 ID';

  @override
  String get renameProvider => '공급자 이름 변경';

  @override
  String get keyEnv => 'API 키 환경 변수';

  @override
  String get keyHint => '로컬 서비스 또는 AWS IAM을 쓰는 Bedrock은 생략 가능';

  @override
  String get resourceRoot => '리소스 루트 URL';

  @override
  String get modelIds => '업스트림 모델 ID, 한 줄에 하나씩';

  @override
  String get providerFallback => '대체 모델 또는 그룹을 우선순위에 따라 한 줄에 하나씩 입력';

  @override
  String get allowProviderFallback => '다른 공급자의 대체 요청 허용';

  @override
  String protocolBase(String value) {
    return '$value 기본 URL';
  }

  @override
  String get catalogUrl => '모델 카탈로그 URL(선택)';

  @override
  String get catalogHint => '비워 두면 기본 카탈로그를 사용합니다';

  @override
  String get readingModels => '모델 불러오는 중';

  @override
  String get readModels => '모델 카탈로그 불러오기';

  @override
  String get requiredField => '필수 항목입니다.';

  @override
  String get createGroup => '라우트 그룹 만들기';

  @override
  String get editGroup => '라우트 그룹 편집';

  @override
  String get groupId => '라우트 그룹 ID';

  @override
  String get raisePriority => '우선순위 높이기';

  @override
  String get removeMember => '구성원 삭제';

  @override
  String get addCandidate => '후보 모델 추가';

  @override
  String get connectRemote => '원격 게이트웨이 연결';

  @override
  String get remoteQuic => '원격 QUIC 주소(/p2p/PeerID 포함)';

  @override
  String get localTunnel => '로컬 터널 수신 주소';

  @override
  String get tunnelHelp =>
      '원격 게이트웨이에서 이 피어 ID를 허용하세요. 로컬 터널에 연결할 때 원격 게이트웨이 키를 사용합니다.';

  @override
  String get loopback => 'HTTP 루프백 주소';

  @override
  String get peerListen => 'P2P 수신 주소(비우면 비활성화)';

  @override
  String get allowedPeers => '허용할 피어 ID, 한 줄에 하나씩';

  @override
  String get rotateMembers => '첫 번째 구성원 순환 선택';
}
