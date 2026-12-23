// ignore: unused_import
import 'package:intl/intl.dart' as intl;

import 'app_localizations.dart';

// ignore_for_file: type=lint

/// The translations for Hindi (`hi`).
class AppLocalizationsHi extends AppLocalizations {
  AppLocalizationsHi([String locale = 'hi']) : super(locale);

  @override
  String get subscriptionUsage => 'सदस्यता का उपयोग';

  @override
  String get registerSubscriptionPlugin => 'सदस्यता प्लगइन रजिस्टर करें';

  @override
  String get connectCopilot => 'GitHub Copilot कनेक्ट करें';

  @override
  String get copilotAdapterFile => 'Crabforge का Copilot अडैप्टर चुनें';

  @override
  String get copilotRuntimeFile =>
      'आधिकारिक Copilot रनटाइम की एक्ज़ीक्यूटेबल फ़ाइल चुनें';

  @override
  String get subscriptionPluginTrust =>
      'केवल भरोसेमंद स्थानीय एक्ज़ीक्यूटेबल फ़ाइलें रजिस्टर करें।';

  @override
  String get subscriptionPluginBrowser =>
      'अपने ब्राउज़र में साइन इन पूरा करें।';

  @override
  String get subscriptionQuotaUnknown =>
      'बचे हुए कोटे की जानकारी उपलब्ध नहीं है';

  @override
  String get subscriptionAccountUnavailable => 'खाते की स्थिति उपलब्ध नहीं है';

  @override
  String get providerAdvanced => 'उन्नत सेटिंग';

  @override
  String get providerProtocol => 'API प्रोटोकॉल';

  @override
  String get providerApiKey => 'API कुंजी (वैकल्पिक)';

  @override
  String get invalidProviderApiKey =>
      'बिना स्पेस के ज़्यादा से ज़्यादा 4096 प्रिंट करने योग्य ASCII वर्ण डालें।';

  @override
  String get customProvider => 'कस्टम प्रदाता';

  @override
  String get providerApiKeyHelp =>
      'कुंजी Crabforge के स्थानीय डेटा फ़ोल्डर में सहेजी जाती है। मौजूदा कुंजी रखने के लिए इसे खाली छोड़ें।';

  @override
  String get quickClientSetup => 'क्लाइंट का त्वरित सेटअप';

  @override
  String get quickClientSetupHelp =>
      'सुझाया गया प्रदाता देखने और इस गेटवे से जुड़ने के लिए कोई उपलब्ध क्लाइंट चुनें।';

  @override
  String get clientCliReady => 'CLI मिला';

  @override
  String get clientAppReady => 'डेस्कटॉप ऐप मिला';

  @override
  String get clientProfileFound => 'स्थानीय प्रोफ़ाइल मिली';

  @override
  String get clientNotDetected => 'CLI नहीं मिला';

  @override
  String get clientInstallGuide => 'इंस्टॉल करने की गाइड';

  @override
  String configureProvider(String name) {
    return '$name कॉन्फ़िगर करें';
  }

  @override
  String get copyLaunchCommand => 'लॉन्च कमांड कॉपी करें';

  @override
  String get clientLaunchHelp =>
      'गेटवे शुरू करें और फिर अपने प्रोजेक्ट में कॉपी किया गया कमांड चलाएँ।';

  @override
  String get clientFixedPort =>
      'क्लाइंट कॉन्फ़िगर करने या लॉन्च कमांड कॉपी करने के लिए गेटवे में एक निश्चित लिसन पोर्ट सेट करें।';

  @override
  String get configureClient => 'क्लाइंट कॉन्फ़िगरेशन सहेजें';

  @override
  String get configureClientHelp =>
      'क्लाइंट के कॉन्फ़िगरेशन में गेटवे का पता और मॉडल कैटलॉग जोड़ें। डिफ़ॉल्ट स्थान इस्तेमाल करें या कोई मौजूदा फ़ाइल चुनें।';

  @override
  String get chooseClientConfig => 'फ़ाइल चुनें';

  @override
  String get openCodeConfigured =>
      'OpenCode में /reload चलाएँ। फिर /connect से गेटवे कुंजी डालें और /models से Crabforge मॉडल चुनें।';

  @override
  String get harnessConfigured =>
      'settings.yaml के लिए CRABFORGE_API_KEY में या Cordis पैच के लिए CRABFORGE_GATEWAY_KEY में गेटवे कुंजी सेट करें। फिर DeepSeek Harness दोबारा खोलें।';

  @override
  String get shellClientConfigured =>
      'गेटवे कुंजी के साथ यह कॉन्फ़िगरेशन खोलने के लिए टर्मिनल में कॉपी किया गया कमांड चलाएँ।';

  @override
  String get clientCommandCopied => 'लॉन्च कमांड कॉपी हो गया';

  @override
  String get clientConnectionSettings => 'कनेक्शन सेटिंग';

  @override
  String get harnessSetupHelp =>
      'DeepSeek Harness में सेटिंग → मॉडल खोलें और कस्टम प्रदाता जोड़ें। नीचे दिए गए प्रदाता आईडी, बेस URL, प्रोटोकॉल और मॉडल आईडी का इस्तेमाल करें। फिर Crabforge की क्लाइंट कुंजी पेस्ट करें।';

  @override
  String get workBuddySetupHelp =>
      'WorkBuddy में सेटिंग → मॉडल → मॉडल जोड़ें खोलें और कस्टम चुनें। उन्नत सेटिंग में कस्टम प्रोटोकॉल चालू करें। एंडपॉइंट, सटीक मॉडल आईडी और Crabforge की क्लाइंट कुंजी पेस्ट करें। एजेंट के काम के लिए टूल कॉलिंग चालू करें।';

  @override
  String get harnessGatewayHelp =>
      'क्लाइंट कुंजी कॉपी करने के लिए गेटवे शुरू करें।';

  @override
  String get accountUsage => 'खाते और बैलेंस';

  @override
  String get agyUsageHelp =>
      'Antigravity CLI में साइन इन करने के बाद मॉडल का कोटा और रीसेट का समय देखने के लिए /usage और AI क्रेडिट का बैलेंस देखने के लिए /credits चलाएँ।';

  @override
  String get agyOpenCli => 'Antigravity CLI खोलें';

  @override
  String get agyManualSignIn => 'प्राधिकरण कोड से साइन इन करें';

  @override
  String get agyAuthorizationHelp =>
      'यदि CLI ब्राउज़र नहीं खोल पाती है, तो उसके दिखाए गए Google पते को ब्राउज़र में खोलें और प्राधिकरण कोड CLI में दर्ज करें। Google तय करता है कि किन खातों और क्षेत्रों में साइन इन उपलब्ध है।';

  @override
  String get agySignInRequired =>
      'Antigravity CLI खोलकर साइन इन करें, फिर यहाँ इस्तेमाल की जानकारी रीफ़्रेश करें।';

  @override
  String get agyLaunchFailed =>
      'Antigravity CLI नहीं खुला। टर्मिनल और Antigravity की सेटिंग जाँचें।';

  @override
  String get agySharedGateway =>
      'Antigravity CLI डेस्कटॉप ऐप के गेटवे का इस्तेमाल कर रहा है। अपने Google खाते का इस्तेमाल करने के लिए यह गेटवे बंद करें या अपने एडमिन से संपर्क करें। आप अब भी सीधे Crabforge मॉडल चला सकते हैं।';

  @override
  String get usageRefresh => 'इस्तेमाल की जानकारी रीफ़्रेश करें';

  @override
  String get usageApiBlocked =>
      'प्रदाता के अनुसार API अनुरोधों के लिए बैलेंस कम है।';

  @override
  String get usageApiBalance => 'API बैलेंस';

  @override
  String get extensions => 'एक्सटेंशन';

  @override
  String get privacyGuard => 'Rust गोपनीयता हुक';

  @override
  String get privacyGuardHelp =>
      'प्रॉम्प्ट में पहचानी गई गोपनीय जानकारी और ईमेल पते रोकता है। क्लाइंट के PATH में crabforge-cli होना ज़रूरी है।';

  @override
  String get requestRedaction =>
      'भेजे जाने वाले अनुरोधों में संवेदनशील डेटा छिपाएँ';

  @override
  String get requestRedactionHelp =>
      'आगे भेजने से पहले JSON में आम API कुंजियाँ, बेयरर टोकन, निजी कुंजियाँ और ईमेल पते छिपाएँ। यह सुविधा चालू होने पर मल्टीपार्ट अपलोड बंद रहते हैं।';

  @override
  String get requestRedactionRunning =>
      'जानकारी छिपाने की सेटिंग बदलने के लिए गेटवे रोकें।';

  @override
  String get noSubscriptionUsage =>
      'इस कुंजी के लिए उपयोग की कोई अवधि नहीं बताई गई।';

  @override
  String quotaUsed(String amount) {
    return '$amount इस्तेमाल हुआ';
  }

  @override
  String quotaBalance(String amount) {
    return 'शेष राशि: $amount';
  }

  @override
  String quotaReset(String time) {
    return '$time पर रीसेट होगा';
  }

  @override
  String get quotaSeparate => 'अलग कोटा या अतिरिक्त उपयोग का बिल';

  @override
  String quotaWindow(String kind) {
    String _temp0 = intl.Intl.selectLogic(kind, {
      'allowance': 'कोटा',
      'month': 'महीना',
      'session': 'सत्र की सीमा',
      'extra': 'अतिरिक्त उपयोग',
      'monthly': 'मासिक क्रेडिट',
      'purchased': 'खरीदे गए क्रेडिट',
      'free': 'मुफ़्त क्रेडिट',
      'credits': 'क्रेडिट',
      'videos': 'वीडियो',
      'other': 'कोटा',
    });
    return '$_temp0';
  }

  @override
  String quotaDuration(String unit, String amount) {
    String _temp0 = intl.Intl.selectLogic(unit, {
      'days': '$amount दिन',
      'hours': '$amount घंटे',
      'other': '$amount मिनट',
    });
    return '$_temp0';
  }

  @override
  String get memorySync => 'स्मृतियाँ सिंक करें';

  @override
  String get backupBucket => 'S3 बकेट और फ़ोल्डर';

  @override
  String get backupAzureContainer => 'Azure खाता, कंटेनर और फ़ोल्डर';

  @override
  String get backupAzureEndpoint => 'Blob एंडपॉइंट URL (वैकल्पिक)';

  @override
  String get backupAzureCredential =>
      'कंटेनर का SAS URL, SAS टोकन या खाते की कुंजी';

  @override
  String get backupEndpoint => 'एंडपॉइंट URL (AWS के लिए वैकल्पिक)';

  @override
  String get backupRegion => 'हस्ताक्षर क्षेत्र (वैकल्पिक)';

  @override
  String get backupPathStyle => 'URL पथ में बकेट का नाम शामिल करें';

  @override
  String get backupAccessKey => 'ऐक्सेस कुंजी आईडी';

  @override
  String get backupSecretKey => 'गुप्त ऐक्सेस कुंजी';

  @override
  String get backupRepository => 'निजी GitHub रिपॉज़िटरी और फ़ोल्डर';

  @override
  String get backupBranch => 'ब्रांच (वैकल्पिक)';

  @override
  String get backupToken => 'सामग्री पढ़ने और लिखने की अनुमति वाला टोकन';

  @override
  String get memorySyncUrl => 'WebDAV फ़ोल्डर या बैकअप का URL';

  @override
  String get memorySyncUser => 'WebDAV उपयोगकर्ता नाम (वैकल्पिक)';

  @override
  String get memorySyncPassword => 'WebDAV पासवर्ड';

  @override
  String get memorySyncPassphrase => 'बैकअप का पासफ़्रेज़';

  @override
  String get memorySyncPreview => 'पूर्वावलोकन';

  @override
  String get memorySyncApply => 'सिंक लागू करें';

  @override
  String get memorySyncComplete => 'सिंक पूरा हुआ';

  @override
  String get syncSaved => 'सहेजा गया गंतव्य';

  @override
  String get syncSave => 'यह गंतव्य सहेजें';

  @override
  String get syncReplace => 'सहेजा गया गंतव्य बदलें';

  @override
  String get syncSaveHelp =>
      'सिंक लागू करने पर क्रेडेंशियल इस डिवाइस पर सहेजे जाते हैं। तय समय पर सिंक के लिए गेटवे का चालू होना ज़रूरी है।';

  @override
  String get syncInterval => 'सिंक का अंतराल';

  @override
  String get syncManual => 'केवल मैन्युअल';

  @override
  String get syncNow => 'अभी सिंक करें';

  @override
  String get syncForget => 'गंतव्य हटाएँ';

  @override
  String get syncFailed => 'पिछला सिंक विफल हुआ।';

  @override
  String get syncLast => 'पिछला सफल सिंक';

  @override
  String get syncNext => 'अगला प्रयास';

  @override
  String get syncRetryAfter => 'फिर से कोशिश करने का समय';

  @override
  String get syncUnavailable =>
      'सहेजे गए क्रेडेंशियल पढ़े नहीं जा सके। आप एक बार सिंक कर सकते हैं या इस गंतव्य को हटाकर फिर से सहेज सकते हैं।';

  @override
  String memorySyncChanges(
    String downloaded,
    String updated,
    String removed,
    String uploaded,
  ) {
    return 'डाउनलोड $downloaded · अपडेट $updated · हटाएँ $removed · अपलोड $uploaded';
  }

  @override
  String get memoryTidy => 'रात में स्मृतियाँ व्यवस्थित करें';

  @override
  String get memoryTidyHelp =>
      'चालू होने पर यह काम स्थानीय समय के अनुसार सुबह 3 बजे के बाद शुरू होता है। गेटवे सहेजी गई स्मृतियाँ चुने गए मॉडल रूट को भेजता है ताकि दोहराई गई और पुरानी बातें पहचानी जा सकें। हाथ से लिखी और पिन की गई स्मृतियाँ सुरक्षित रहती हैं।';

  @override
  String get memoryTidyRun => 'अभी व्यवस्थित करें';

  @override
  String get memoryTidyUndo => 'पिछले बदलाव वापस लें';

  @override
  String memoryTidyChanged(String count) {
    return 'बदली गई स्मृतियाँ ($count)';
  }

  @override
  String memoryTidyRestored(String count) {
    return 'वापस लिए गए बदलाव ($count)';
  }

  @override
  String get interfaceFont => 'इंटरफ़ेस फ़ॉन्ट';

  @override
  String get importSlashCommands => 'स्लैश कमांड इंपोर्ट करें';

  @override
  String get commandImportSource =>
      'Markdown या TOML फ़ाइल, स्थानीय फ़ोल्डर या Git URL';

  @override
  String get commandChooseFile => 'कमांड फ़ाइल चुनें';

  @override
  String get projectHookAssignment => 'प्रोजेक्ट हुक असाइनमेंट बदलें';

  @override
  String get sharedSubagents => 'साझा सबएजेंट';

  @override
  String get importSubagents => 'सबएजेंट आयात करें';

  @override
  String get subagentImportSource =>
      'Markdown फ़ाइल, स्थानीय फ़ोल्डर या Git URL';

  @override
  String get subagentChooseFile => 'Markdown फ़ाइल चुनें';

  @override
  String get subagentChooseFolder => 'स्रोत फ़ोल्डर चुनें';

  @override
  String get subagentScanSource => 'स्रोत स्कैन करें';

  @override
  String get subagentImportTruncated =>
      'स्रोत का केवल एक भाग स्कैन किया गया। अधिक फ़ाइलें देखने के लिए छोटा फ़ोल्डर चुनें।';

  @override
  String subagentImportStatus(String status) {
    String _temp0 = intl.Intl.selectLogic(status, {
      'update': 'अपडेट उपलब्ध है',
      'unchanged': 'पहले से आयातित',
      'edited': 'स्थानीय बदलाव सुरक्षित हैं',
      'other': '',
    });
    return '$_temp0';
  }

  @override
  String get findNativeResources => 'मौजूदा फ़ाइलें ढूँढें';

  @override
  String get noNativeResources => 'कोई मौजूदा फ़ाइल नहीं मिली';

  @override
  String get nativeResourceScanLimit =>
      'मिली हुई पहली 512 फ़ाइलें दिखाई जा रही हैं।';

  @override
  String get adoptResourceDetails =>
      'Crabforge इस फ़ाइल को उसके मौजूदा स्थान पर प्रबंधित करेगा। क्लाइंट से असाइनमेंट हटाने पर बिना बदलाव वाली फ़ाइल हट सकती है।';

  @override
  String get agentSubagents => 'उप-एजेंट';

  @override
  String get agentCommands => 'स्लैश कमांड';

  @override
  String get addSubagent => 'उप-एजेंट जोड़ें';

  @override
  String get addSlashCommand => 'स्लैश कमांड जोड़ें';

  @override
  String get resourceUserScope => 'उपयोगकर्ता प्रोफ़ाइल';

  @override
  String get noAgentResources => 'कोई प्रविष्टि सहेजी नहीं गई है';

  @override
  String get resourcePlacements => 'प्रकाशन का विवरण';

  @override
  String get agentResourceName => 'नाम';

  @override
  String get agentResourceDescription => 'विवरण';

  @override
  String get agentResourcePrompt => 'प्रॉम्प्ट';

  @override
  String get resourceSkillNames => 'कौशल के नाम, प्रति पंक्ति एक';

  @override
  String get resourceMcpNames => 'MCP सर्वर के नाम, प्रति पंक्ति एक';

  @override
  String get commandArgumentHelp =>
      'सभी आर्ग्युमेंट के लिए \$ARGUMENTS और संगत क्लाइंट में अलग-अलग आर्ग्युमेंट के लिए \$1, \$2 आदि इस्तेमाल करें।';

  @override
  String get agentHooks => 'हुक';

  @override
  String get syncHooks => 'हुक की परिभाषाएँ सिंक करें';

  @override
  String get syncHooksHelp =>
      'कमांड, इवेंट, मिलान की शर्तें और टाइमआउट सिंक करें। क्लाइंट और प्रोजेक्ट के असाइनमेंट इसी डिवाइस पर रहते हैं। डाउनलोड की गई हर कमांड को असाइन करने से पहले जाँचें।';

  @override
  String get addHook => 'हुक जोड़ें';

  @override
  String get editHook => 'हुक संपादित करें';

  @override
  String get adoptHook => 'हुक का प्रबंधन करें';

  @override
  String get noHooks => 'कोई हुक सहेजा नहीं गया है';

  @override
  String get installedHooks => 'क्लाइंट सेटिंग में हुक';

  @override
  String get removeInstalledHook => 'इंस्टॉल किया गया हुक हटाएँ';

  @override
  String get hookBackups => 'हुक बैकअप';

  @override
  String get restoreHookBackup => 'हुक बैकअप बहाल करें';

  @override
  String get hookBackupRestored => 'बहाल किया गया';

  @override
  String get hookBackupChanged => 'क्लाइंट सेटिंग बदल गई हैं';

  @override
  String get hookBackupUnavailable => 'मूल प्रोफ़ाइल या फ़ाइल उपलब्ध नहीं है';

  @override
  String get hookName => 'हुक का नाम';

  @override
  String get hookDescription => 'विवरण (वैकल्पिक)';

  @override
  String get hookEvent => 'इवेंट';

  @override
  String get hookMatcher => 'मिलान की शर्त';

  @override
  String get hookAllTools => 'सभी टूल';

  @override
  String get hookShellTool => 'शेल कमांड';

  @override
  String get hookEditTool => 'फ़ाइल संपादन';

  @override
  String get hookCommand => 'क्लाइंट द्वारा चलाई जाने वाली कमांड';

  @override
  String get hookTimeout => 'सेकंड में समय सीमा (वैकल्पिक)';

  @override
  String get hookTurnEnd => 'टर्न का अंत';

  @override
  String get hookAfterTool => 'टूल के इस्तेमाल के बाद';

  @override
  String get hookBeforeTool => 'टूल के इस्तेमाल से पहले';

  @override
  String get hookPrompt => 'प्रॉम्प्ट भेजने पर';

  @override
  String get hookSessionStart => 'सेशन शुरू होने पर';

  @override
  String get hookExisting => 'ऐसा हुक पहले से मौजूद है';

  @override
  String get hookConflict => 'मौजूदा हुक बनाए रखे गए';

  @override
  String get agentEnvironment => 'एनवायरनमेंट वैरिएबल';

  @override
  String get syncEnvironment => 'वैरिएबल के नाम सिंक करें';

  @override
  String get syncEnvironmentHelp =>
      'केवल नाम साझा किए जाते हैं। मान और क्लाइंट असाइनमेंट इसी डिवाइस पर रहते हैं। डाउनलोड किए गए वैरिएबल को असाइन करने से पहले इस डिवाइस पर उसका मान दर्ज करें।';

  @override
  String get noEnvironmentVariables => 'कोई वैरिएबल सेव नहीं है';

  @override
  String get addVariable => 'वैरिएबल जोड़ें';

  @override
  String get editVariable => 'वैरिएबल संपादित करें';

  @override
  String get variableName => 'वैरिएबल का नाम';

  @override
  String get variableValue => 'मान';

  @override
  String get showVariableValue => 'मान दिखाएँ';

  @override
  String get hideVariableValue => 'मान छिपाएँ';

  @override
  String get nativeVariableExists => 'पहले से सेट है';

  @override
  String get nativeVariableConflict => 'मौजूदा मान रखा गया';

  @override
  String get memoryLibrary => 'स्मृति';

  @override
  String get agentRules => 'नियम';

  @override
  String get agentSkills => 'कौशल';

  @override
  String get skillGroups => 'कौशल समूह';

  @override
  String get editSkillGroup => 'कौशल समूह संपादित करें';

  @override
  String get skillGroupHelp =>
      'चुने गए कौशल पिछले समूह से इस समूह में आ जाएँगे। क्लाइंट असाइनमेंट वैसे ही रहेंगे।';

  @override
  String get ungroupSkills => 'समूह भंग करें';

  @override
  String get ungroupedSkills => 'बिना समूह के';

  @override
  String get noMatchingSkills => 'कोई मेल खाता कौशल नहीं मिला';

  @override
  String get skillGroupsSkipped =>
      'समूह के बदलाव छोड़ दिए गए। सभी कौशल उपलब्ध हैं या नहीं, इसकी जाँच करें और नए या असंगत समूहों की समीक्षा करें।';

  @override
  String get importSkill => 'कौशल आयात करें';

  @override
  String get applySkills => 'कौशल लागू करें';

  @override
  String get noSkills => 'कोई कौशल आयात नहीं हुआ';

  @override
  String get editSkill => 'कौशल असाइनमेंट संपादित करें';

  @override
  String get skillSourceFolder => 'स्थानीय फ़ोल्डर या Git URL';

  @override
  String get checkSkillUpdate => 'अपडेट देखें';

  @override
  String get browseRepositorySkills => 'स्रोत में स्किल देखें';

  @override
  String get noRepositorySkills => 'इस स्रोत में कोई और स्किल नहीं मिला।';

  @override
  String get dismissSkillCandidate => 'स्किल छिपाएँ';

  @override
  String get skillUpToDate => 'स्किल की फ़ाइलें अप टू डेट हैं।';

  @override
  String get skillUpdateAvailable =>
      'स्किल की नई फ़ाइलें उपलब्ध हैं। उन्हें लागू करने के लिए फ़ाइलें फिर से इंपोर्ट करें।';

  @override
  String get skillRemovedUpstream =>
      'चुने हुए फ़ोल्डर में अब SKILL.md नहीं है।';

  @override
  String get installedSkills => 'इंस्टॉल किए गए स्किल';

  @override
  String get adoptSkill => 'Crabforge में प्रबंधित करें';

  @override
  String get adoptSkillHint =>
      'Crabforge इन फ़ाइलों की एक कॉपी सहेजेगा और इस फ़ोल्डर को प्रबंधित करेगा। असाइनमेंट हटाने पर अपरिवर्तित फ़ोल्डर हटाया जा सकता है।';

  @override
  String get mcpLibrary => 'MCP लाइब्रेरी';

  @override
  String get mcpOAuthClient => 'सार्वजनिक OAuth क्लाइंट आईडी (वैकल्पिक)';

  @override
  String get mcpAccountLabel => 'खाते का नाम';

  @override
  String get mcpAddAccount => 'खाता जोड़ें';

  @override
  String get mcpExpired => 'ऐक्सेस वापस पाने के लिए फिर से साइन इन करें';

  @override
  String get mcpOAuthHelp =>
      'ब्राउज़र में साइन इन करें। साइन इन रहने पर इस डिवाइस पर केवल गेटवे का मालिक इस सर्वर का उपयोग कर सकता है। अपने आप पंजीकरण के लिए आईडी खाली छोड़ें।';

  @override
  String get assignMcpServer => 'इस प्रोजेक्ट को असाइन करें';

  @override
  String get unassignMcpServer => 'इस प्रोजेक्ट से असाइनमेंट हटाएँ';

  @override
  String get syncMcpLibrary => 'असाइनमेंट सिंक करें';

  @override
  String get syncMcpDefinitions => 'सर्वर परिभाषाएँ सिंक करें';

  @override
  String get syncCommands => 'स्लैश कमांड सिंक करें';

  @override
  String get syncSubagents => 'उप-एजेंट सिंक करें';

  @override
  String get syncResourcesHelp =>
      'अपनी लाइब्रेरी की परिभाषाएँ सिंक करें। डाउनलोड किए गए प्रॉम्प्ट किसी क्लाइंट या प्रोजेक्ट को असाइन करने से पहले जाँचें। पूर्वावलोकन में प्रॉम्प्ट का आकार और छोटा फ़िंगरप्रिंट दिखता है।';

  @override
  String get syncResourcesSkipped =>
      'उपयोग में, संवेदनशील, असंगत या समीक्षा की प्रतीक्षा में मौजूद परिभाषाएँ छोड़ दी गईं';

  @override
  String get syncMcpDefinitionsHelp =>
      'एन्क्रिप्ट किए गए बैकअप में सर्वर परिभाषाएँ जाँचें। डाउनलोड किए गए सर्वर शुरू में बंद रहते हैं। साइन-इन और प्रोजेक्ट असाइनमेंट इसी डिवाइस पर रहते हैं। क्रेडेंशियल के लिए एनवायरनमेंट वेरिएबल के संदर्भ इस्तेमाल करें।';

  @override
  String get syncMcpDefinitionsSkipped =>
      'स्थानीय सेटिंग या क्रेडेंशियल सुरक्षित रखने के लिए छोड़े गए सर्वर';

  @override
  String get refreshSkill => 'फ़ाइलें फिर से आयात करें';

  @override
  String get projectMcp => 'प्रोजेक्ट MCP';

  @override
  String get addMcpServer => 'MCP सर्वर जोड़ें';

  @override
  String get editMcpServer => 'MCP सर्वर संपादित करें';

  @override
  String get noMcpServers => 'कोई MCP सर्वर कॉन्फ़िगर नहीं है';

  @override
  String get mcpServerName => 'सर्वर का नाम';

  @override
  String get mcpShared => 'सक्रिय होने पर MCP राउटर इस्तेमाल करें';

  @override
  String get mcpOnDemand =>
      '10 से अधिक टूल होने पर बिना टूल खोज वाले क्लाइंट में ज़रूरत के अनुसार लोड करें';

  @override
  String get mcpSessionAgents =>
      'स्थानीय MCP क्लाइंट को इन एजेंटों की बातचीत और टूल आउटपुट खोजने और पढ़ने दें';

  @override
  String get mcpKeepAlive => 'निष्क्रिय रहने पर भी सर्वर चालू रखें';

  @override
  String get mcpIdle => 'निष्क्रियता की समय सीमा (सेकंड)';

  @override
  String get mcpDisabledTools => 'बंद किए गए टूल, कॉमा से अलग करें';

  @override
  String get addRule => 'नियम जोड़ें';

  @override
  String get editRule => 'नियम संपादित करें';

  @override
  String get syncRules => 'नियम लागू करें';

  @override
  String get syncRuleDefinitions => 'नियम सिंक करें';

  @override
  String get syncSkills => 'कौशल सिंक करें';

  @override
  String get syncPlugins => 'प्लगइन बंडल सिंक करें';

  @override
  String get syncPluginsHelp =>
      'एन्क्रिप्ट किए गए बैकअप में प्लगइन के पूरे फ़ोल्डर मर्ज करें। किसी प्रोजेक्ट से जोड़ने से पहले डाउनलोड की गई फ़ाइलों की जाँच करें। स्रोत, इंस्टॉलेशन और प्रोजेक्ट असाइनमेंट इसी डिवाइस पर रहते हैं।';

  @override
  String get syncSkillsHelp =>
      'समूह, SKILL.md और स्क्रिप्ट सहित उससे जुड़ी फ़ाइलें सिंक करें। स्रोत पथ और क्लाइंट असाइनमेंट इसी डिवाइस पर रहते हैं। कौशल असाइन करने से पहले डाउनलोड की गई फ़ाइलें जाँचें।';

  @override
  String get syncRuleDefinitionsHelp =>
      'Markdown और फ़ाइल पैटर्न सिंक करें। डाउनलोड किए गए नियम अपने आप असाइन नहीं होते। क्लाइंट चुनने से पहले सामग्री और दायरा जाँचें। बिना पैटर्न वाले नियम हर बातचीत पर लागू होते हैं।';

  @override
  String get noRules => 'कोई नियम सहेजा नहीं गया है';

  @override
  String get ruleName => 'नियम का नाम';

  @override
  String get ruleBody => 'Markdown निर्देश';

  @override
  String get rulePaths => 'पथ पैटर्न (वैकल्पिक, हर पंक्ति में एक)';

  @override
  String get ruleRequired => 'यह फ़ील्ड ज़रूरी है।';

  @override
  String ruleStatus(String value) {
    String _temp0 = intl.Intl.selectLogic(value, {
      'applied': 'लागू',
      'pending': 'लंबित',
      'removed': 'हटाया गया',
      'conflict': 'मौजूदा फ़ाइल सुरक्षित रखी गई',
      'other': 'लागू नहीं हो सका',
    });
    return '$_temp0';
  }

  @override
  String get agentSessions => 'स्थानीय सत्र';

  @override
  String get allAgents => 'सभी एजेंट';

  @override
  String get noAgentSessions => 'कोई स्थानीय सत्र नहीं मिला';

  @override
  String unreadableSessions(int count) {
    return 'ऐसी सत्र फ़ाइलें जिन्हें पढ़ा नहीं जा सका ($count)';
  }

  @override
  String get copySessionId => 'सत्र आईडी कॉपी करें';

  @override
  String get sessionWorkingFolder => 'कार्य फ़ोल्डर';

  @override
  String get sessionProfileFolder => 'प्रोफ़ाइल फ़ोल्डर';

  @override
  String get distillTitle => 'स्मृतियाँ निकालें';

  @override
  String get distillPreview =>
      'चुने गए मॉडल रूट पर भेजने से पहले नीचे दिए गए उपयोगकर्ता संदेशों की समीक्षा करें। नई स्मृतियाँ समीक्षा के लिए सहेजी जाएँगी।';

  @override
  String get distillSend => 'मॉडल को भेजें';

  @override
  String get distillEmpty => 'समीक्षा के लिए कोई नई स्मृति नहीं मिली।';

  @override
  String get memorySourceQuote => 'सत्र से उद्धरण';

  @override
  String get agentInstructions => 'उपयोगकर्ता निर्देश';

  @override
  String get instructionSets => 'निर्देश सेट';

  @override
  String get linkInstructions => 'Markdown फ़ाइल लिंक करें';

  @override
  String get linkedInstructionsHelp =>
      'प्रकाशित करते समय फ़ाइल की मौजूदा सामग्री पढ़ी जाती है। लिंक किए गए सेट इसी डिवाइस पर रहते हैं। टेक्स्ट बदलने के लिए मूल फ़ाइल में बदलाव करें।';

  @override
  String get followInstructions =>
      'लिंक की गई फ़ाइलें बदलने पर इस क्लाइंट को अपडेट करें';

  @override
  String get stopFollowingInstructions =>
      'फ़ाइलों के अपने आप होने वाले अपडेट रोकें';

  @override
  String get instructionSetIdHelp =>
      'अधिकतम 128 वर्णों की विशिष्ट आईडी दें। शुरुआत A–Z, a–z या 0–9 से करें। बिंदु, हाइफ़न और अंडरस्कोर भी मान्य हैं।';

  @override
  String get addInstructionSet => 'नया निर्देश सेट';

  @override
  String get editInstructionSet => 'निर्देश सेट संपादित करें';

  @override
  String get instructionSetHelp =>
      'चुने गए क्लाइंट के लिए सक्रिय सेट क्रम से जोड़े जाते हैं। इस क्लाइंट के प्रबंधित निर्देश बदलने से पहले पूर्वावलोकन देखें।';

  @override
  String get instructionExtra => 'क्लाइंट के अतिरिक्त निर्देश';

  @override
  String get publishInstructions => 'निर्देश प्रकाशित करें';

  @override
  String get noInstructions => 'इस क्लाइंट के लिए कोई निर्देश नहीं चुना गया है';

  @override
  String get syncInstructions => 'निर्देश सेट सिंक करें';

  @override
  String get syncInstructionsHelp =>
      'नाम और Markdown सिंक करें। डाउनलोड किए गए सेट शुरू में बंद रहते हैं। क्लाइंट चयन, अतिरिक्त निर्देश और प्रकाशन इस डिवाइस पर ही रहते हैं।';

  @override
  String get moveEarlier => 'ऊपर ले जाएँ';

  @override
  String get moveLater => 'नीचे ले जाएँ';

  @override
  String get antigravitySharedInstructions =>
      'Antigravity और agy एक ही फ़ाइल का उपयोग करते हैं। यहाँ मेमोरी प्रकाशित करने पर दोनों क्लाइंट वैश्विक और agy के नोट पढ़ सकेंगे।';

  @override
  String get agentMemoryDigest => 'उपयोगकर्ता की स्मृति';

  @override
  String get agentMemoryDigestHelp =>
      'प्रकाशित करने पर वैश्विक स्मृति और इस एजेंट की स्मृति उसके उपयोगकर्ता निर्देशों में लिखी जाती हैं।';

  @override
  String get autoPublishAgentMemory => 'स्मृति रोज़ प्रकाशित करें';

  @override
  String get autoPublishAgentMemoryHelp =>
      'गेटवे चालू रहने पर इस फ़ाइल में सक्रिय स्मृतियों का सारांश रोज़ अपडेट करें।';

  @override
  String get agentMemoryDigestEmpty =>
      'प्रकाशित करने के लिए कोई सक्रिय वैश्विक या एजेंट स्मृति नहीं है।';

  @override
  String get projectMemory => 'प्रोजेक्ट की स्मृति';

  @override
  String get publishMemory => 'सारांश प्रकाशित करें';

  @override
  String get projectMemoryHelp =>
      'सारांश प्रोजेक्ट के निर्देशों में लिखा जाता है। फ़ाइल तक पहुँच रखने वाला कोई भी व्यक्ति उसे पढ़ सकता है।';

  @override
  String get projectMemoryEmpty =>
      'इस प्रोजेक्ट में प्रकाशित करने के लिए कोई सक्रिय स्मृति नहीं है।';

  @override
  String get searchMemories => 'स्मृतियाँ खोजें';

  @override
  String get unreadableMemories => 'पढ़ी न जा सकने वाली स्मृति फ़ाइलें';

  @override
  String get noMemoriesFound => 'कोई मेल खाती स्मृति नहीं मिली';

  @override
  String get addMemory => 'स्मृति जोड़ें';

  @override
  String get editMemory => 'स्मृति संपादित करें';

  @override
  String get memoryScope => 'दायरा';

  @override
  String get memoryTags => 'टैग, हर पंक्ति में एक';

  @override
  String get memoryWhy => 'कारण (वैकल्पिक)';

  @override
  String get memoryKindLabel => 'प्रकार';

  @override
  String get memoryStateLabel => 'स्थिति';

  @override
  String get pinMemory => 'स्मृति पिन करें';

  @override
  String memoryKind(String value) {
    String _temp0 = intl.Intl.selectLogic(value, {
      'profile': 'प्रोफ़ाइल',
      'preference': 'पसंद',
      'rule': 'नियम',
      'reference': 'संदर्भ',
      'fact': 'तथ्य',
      'procedure': 'प्रक्रिया',
      'episode': 'घटना',
      'other': 'प्रकार',
    });
    return '$_temp0';
  }

  @override
  String memoryState(String value) {
    String _temp0 = intl.Intl.selectLogic(value, {
      'active': 'सक्रिय',
      'candidate': 'समीक्षा बाकी',
      'archived': 'संग्रहीत',
      'superseded': 'प्रतिस्थापित',
      'other': 'सभी स्थितियाँ',
    });
    return '$_temp0';
  }

  @override
  String get projectInstructions => 'प्रोजेक्ट निर्देश';

  @override
  String get projectFolder => 'प्रोजेक्ट फ़ोल्डर';

  @override
  String get openProject => 'प्रोजेक्ट खोलें';

  @override
  String get restoreInstructions => 'पिछला संस्करण बहाल करें';

  @override
  String get relayFallback =>
      'सीधा कनेक्शन विफल होने पर रिले सर्किट का पता (वैकल्पिक)';

  @override
  String get listView => 'सूची दृश्य';

  @override
  String get gridView => 'ग्रिड दृश्य';

  @override
  String get gatewayProtocol => 'गेटवे प्रोटोकॉल';

  @override
  String get nativeModelProtocol => 'हर मॉडल का मूल प्रोटोकॉल इस्तेमाल करें';

  @override
  String get roleModels => 'भूमिका के लिए मॉडल';

  @override
  String get roleModelId => 'मॉडल आईडी';

  @override
  String get resetRole => 'भूमिका रीसेट करें';

  @override
  String get syncModelCatalog => 'मॉडल सूची सिंक करें';

  @override
  String get thinkingLevels => 'तर्क के स्तर';

  @override
  String get sessionThinking => 'सत्र का तर्क स्तर';

  @override
  String get mcpVision => 'MCP इमेज पहचान';

  @override
  String get mcpGeneration => 'MCP से इमेज और वीडियो बनाना';

  @override
  String get mcpImageModel => 'इमेज बनाने का मॉडल';

  @override
  String get mcpVideo => 'वीडियो बनाने की अनुमति दें';

  @override
  String get mcpVideoModel => 'वीडियो बनाने का मॉडल';

  @override
  String get mcpWebSearch => 'वेब खोजें और पेज पढ़ें';

  @override
  String get mcpWebSearchHelp =>
      'MCP राउटर बंद होने पर भी Codex खोज सकता है। MCP के ज़रिए दोनों टूल उपलब्ध कराने के लिए राउटर चालू करें।';

  @override
  String get mcpSearchCount => 'खोज के नतीजों की डिफ़ॉल्ट संख्या';

  @override
  String get mcpMergeSearch => 'इसके नतीजे भी मिलाएँ…';

  @override
  String get mcpFallbackSearch => 'वैकल्पिक सेवा जोड़ें…';

  @override
  String get searchFallbackHelp =>
      'वैकल्पिक सेवाएँ क्रम से आज़माई जाती हैं। अगर मुख्य सेवा का कोटा या क्रेडिट खत्म हो जाए या अनुरोधों की दर सीमा पूरी हो जाए और सभी विकल्प विफल हों, तो गेटवे दो और अधिकृत प्रदाताओं को आज़मा सकता है।';

  @override
  String get searchApiPlan => 'अतिरिक्त खोज API';

  @override
  String get searchApiFirst => 'पहले खोज API आज़माएँ';

  @override
  String get managedSearch => 'चैट में गेटवे खोज का उपयोग करें';

  @override
  String get managedSearchHelp =>
      'चैट और Codex में लाइव वेब खोज के लिए इस योजना का उपयोग करें। पिन किए गए खातों और कैश या इंडेक्स में खोज के लिए मूल रूट बना रहता है।';

  @override
  String get codexWebRunKeep => 'प्रोफ़ाइल की सेटिंग रखें';

  @override
  String get codexWebRunLive => 'लाइव खोज';

  @override
  String get codexWebRunCached => 'सिर्फ़ कैश से';

  @override
  String get codexWebRunHelp =>
      'नई प्रोफ़ाइल में खोज बंद रहती है। लाइव खोज गेटवे से होती है। कैश में खोजने के लिए संगत रिले चाहिए।';

  @override
  String get searchApiOrderHelp =>
      'पहला विकल्प विफल होने पर गेटवे क्वेरी को दूसरे विकल्प पर भेजता है। खोज पूरी होने पर कोई नतीजा न मिले तो क्वेरी समाप्त हो जाती है।';

  @override
  String get mcpOptionalKey => 'वैकल्पिक';

  @override
  String get mcpKeySelection => 'API कुंजी का चयन';

  @override
  String get mcpRotateKeys => 'बारी-बारी से कुंजियाँ चुनें';

  @override
  String get mcpOrderedKeys => 'क्रम से कुंजियाँ चुनें';

  @override
  String get thinkingAuto => 'स्वचालित';

  @override
  String get thinkingMinimal => 'न्यूनतम';

  @override
  String get thinkingLow => 'कम';

  @override
  String get thinkingMedium => 'मध्यम';

  @override
  String get thinkingHigh => 'उच्च';

  @override
  String get thinkingExtraHigh => 'बहुत उच्च';

  @override
  String get thinkingMax => 'अधिकतम';

  @override
  String get ompProfile => 'Oh My Pi प्रोफ़ाइल';

  @override
  String get advisorSettings => 'सलाहकार सेटिंग';

  @override
  String get advisorReview => 'समीक्षा का समय';

  @override
  String get advisorWait => 'प्रतीक्षा से पहले लंबित समीक्षाओं की संख्या';

  @override
  String get advisorWake => 'फिर से शुरू करने के लिए न्यूनतम गंभीरता';

  @override
  String get inheritSetting => 'डिफ़ॉल्ट सेटिंग का उपयोग करें';

  @override
  String get everyTurn => 'हर चरण पर';

  @override
  String get runEnd => 'रन के अंत में';

  @override
  String get allReviews => 'सभी समीक्षाओं की प्रतीक्षा करें';

  @override
  String get minorNote => 'मामूली समस्या';

  @override
  String get concernNote => 'चिंता का विषय';

  @override
  String get blockerNote => 'बाधा';

  @override
  String get memberPatterns => 'मॉडल पैटर्न, हर पंक्ति में एक';

  @override
  String get automaticDistillation => 'स्वचालित स्मृति निष्कर्षण';

  @override
  String get automaticDistillationHelp =>
      'गेटवे चालू होने पर Crabforge निष्क्रिय सत्रों के उपयोगकर्ता संदेश चुने हुए मॉडल रूट पर भेजता है। सुझाई गई स्मृतियों की समीक्षा स्मृति लाइब्रेरी में करें।';

  @override
  String get distillationEnabled => 'सक्षम';

  @override
  String get distillationLookback => 'पिछले दिनों की संख्या';

  @override
  String get allSessions => 'सूची के सभी सत्र';

  @override
  String get distillationRun => 'अभी पढ़ें';

  @override
  String distillationStarted(String date, String time) {
    return 'पिछली बार $date को $time पर शुरू हुआ';
  }

  @override
  String distillationSummary(String attempted, String read, String proposed) {
    return 'प्रयास $attempted · पढ़े गए सत्र $read · नए सुझाव $proposed';
  }

  @override
  String get reviewMemoryCandidates => 'सुझाई गई यादों की समीक्षा करें';

  @override
  String get pluginBundles => 'साझा प्लगइन लाइब्रेरी';

  @override
  String get piProjectPackages => 'Pi प्रोजेक्ट पैकेज';

  @override
  String get claudeProjectPackages => 'Claude Code प्रोजेक्ट प्लगइन';

  @override
  String get codexProjectPackages => 'Codex प्रोजेक्ट प्लगइन';

  @override
  String get antigravityProjectPackages => 'Antigravity प्रोजेक्ट प्लगइन';

  @override
  String get workspacePluginConfirm =>
      'इस विश्वसनीय प्रोजेक्ट को खोलने पर क्लाइंट समीक्षा किए गए प्लगइन का कोड चला सकता है।';

  @override
  String get claudePackageConfirm =>
      'Claude Code इस प्रोजेक्ट के लिए समीक्षा किया गया प्लगइन इंस्टॉल करेगा। प्रोजेक्ट खोलने पर Claude Code प्लगइन के हुक चला सकता है।';

  @override
  String get piPackageConfirm =>
      'किसी विश्वसनीय प्रोजेक्ट को खोलने पर Pi पैकेजों के एक्सटेंशन चला सकता है।';

  @override
  String get piExportAssignments => 'असाइनमेंट निर्यात करें';

  @override
  String get piApplyAssignments => 'असाइनमेंट लागू करें';

  @override
  String get piAssignmentsTooLarge => 'असाइनमेंट फ़ाइल 1 MiB से बड़ी है।';

  @override
  String piPackageStatus(String status) {
    String _temp0 = intl.Intl.selectLogic(status, {
      'available': 'असाइन करने के लिए उपलब्ध',
      'applied': 'असाइन किया गया',
      'pending': 'सिंक के लिए तैयार',
      'detached': 'पैकेज लाइब्रेरी से हटाया गया',
      'conflict': 'पूर्व प्रविष्टि रखी गई',
      'other': '',
    });
    return '$_temp0';
  }

  @override
  String get importPluginBundle => 'प्लगइन बंडल आयात करें';

  @override
  String get previewPluginBundle => 'बंडल का पूर्वावलोकन';

  @override
  String get pluginBundleSource => 'प्लगइन फ़ोल्डर, मैनिफ़ेस्ट या Git URL';

  @override
  String get noPluginBundles => 'कोई प्लगइन बंडल सहेजा नहीं गया है।';

  @override
  String get otherPluginEntries => 'अन्य मैनिफ़ेस्ट प्रविष्टियाँ';

  @override
  String get noBundleResources => 'इस फ़ाइल में कोई संसाधन नहीं है।';

  @override
  String get copyBundleResource => 'लाइब्रेरी में कॉपी करें';

  @override
  String get bundleResourceCopied => 'लाइब्रेरी में कॉपी किया गया';

  @override
  String get openPluginArchive => 'TAR संग्रह खोलें';

  @override
  String get exportPluginArchive => 'प्लगइन संग्रह निर्यात करें';

  @override
  String get pluginArchiveSaved => 'प्लगइन संग्रह सहेजा गया';

  @override
  String get pluginCatalog => 'प्लगइन ब्राउज़ करें';

  @override
  String get noAvailablePlugins =>
      'इन मार्केटप्लेस में कोई प्लगइन उपलब्ध नहीं है।';

  @override
  String get exportPluginSettings => 'प्लगइन सेटिंग निर्यात करें';

  @override
  String get importPluginSettings => 'प्लगइन सेटिंग आयात करें';

  @override
  String get claudePlugins => 'Claude Code प्लगइन';

  @override
  String get pluginMarketplaces => 'प्लगइन मार्केटप्लेस';

  @override
  String get addPluginMarketplace => 'मार्केटप्लेस जोड़ें';

  @override
  String get pluginSource => 'मार्केटप्लेस का पथ या URL';

  @override
  String get installPlugin => 'प्लगइन इंस्टॉल करें';

  @override
  String get nativePluginRegistry => 'नेटिव प्लगइन रजिस्ट्री';

  @override
  String get nativePluginOpenIndex => 'रजिस्ट्री फ़ाइल खोलें';

  @override
  String get nativePluginSearch => 'प्लगइन खोजें';

  @override
  String get nativePluginNoResults => 'कोई मेल खाता प्लगइन नहीं मिला';

  @override
  String get nativePluginUnavailable =>
      'इस प्लेटफ़ॉर्म के लिए कोई एक्ज़ीक्यूटेबल फ़ाइल उपलब्ध नहीं है';

  @override
  String get nativePluginDigest => 'प्रकाशक की रिलीज़ का SHA-256';

  @override
  String get nativePluginRuntime => 'स्थानीय रनटाइम चुनें';

  @override
  String get pluginLocalProfile =>
      'प्लगइन को मेरे मौजूदा CLI साइन-इन का उपयोग करने दें';

  @override
  String get pluginVerifiedBundle =>
      'मैंने रिलीज़ पैकेज सत्यापित किया है। साथ दिया गया SHA-256 उपयोग करें।';

  @override
  String get pluginStandardBilling =>
      'Z.ai या BigModel के मानक API का शुल्क अलग से लगता है। Coding Plan कुंजी का उपयोग न करें।';

  @override
  String get pluginFreeModels => 'OpenCode CLI · केवल निःशुल्क Zen चैट मॉडल';

  @override
  String get nativePluginTrust =>
      'यह प्रोग्राम आपकी उपयोगकर्ता अनुमतियों के साथ चलेगा। इंस्टॉल करने से पहले प्रकाशक की पुष्टि करें।';

  @override
  String get updatePlugin => 'प्लगइन अपडेट करें';

  @override
  String get enablePlugin => 'प्लगइन चालू करें';

  @override
  String get disablePlugin => 'प्लगइन बंद करें';

  @override
  String get pluginEnabled => 'चालू है';

  @override
  String get noClaudePlugins =>
      'इस दायरे में कोई Claude Code प्लगइन इंस्टॉल नहीं है।';

  @override
  String get shareGroup => 'साझा करने के लिए समूह कॉपी करें';

  @override
  String get groupCopied => 'समूह क्लिपबोर्ड पर कॉपी किया गया';

  @override
  String get importGroup => 'समूह आयात करें';

  @override
  String get sharedGroupText => 'साझा किए गए समूह का टेक्स्ट';

  @override
  String get replaceGroup => 'समान आईडी वाले मौजूदा समूह को बदलें';

  @override
  String get missingMembers => 'अनुपलब्ध सदस्य';

  @override
  String get replacedMembers => 'बदले गए सदस्य';

  @override
  String routeSession(String id) {
    return 'सत्र $id';
  }

  @override
  String get enableGroup => 'समूह चालू करें';

  @override
  String get disableGroup => 'समूह बंद करें';

  @override
  String get listGroupModels => 'क्लाइंट की मॉडल सूची में समूह के मॉडल दिखाएँ';

  @override
  String get copyGroup => 'समूह की प्रतिलिपि बनाएँ';

  @override
  String get groupNote => 'समूह का नोट (वैकल्पिक)';

  @override
  String get firstContentSeconds => 'पहली सामग्री की समय सीमा (सेकंड)';

  @override
  String get groupFirstContentHelp =>
      'ऊपरी स्तर की सेटिंग अपनाने के लिए 0 या सदस्य की प्रतीक्षा के लिए -1 डालें।';

  @override
  String get defaultFirstContentHelp =>
      'रूटिंग समूहों की डिफ़ॉल्ट सेटिंग। हर सदस्य की प्रतीक्षा के लिए 0 या -1 डालें।';

  @override
  String get invalidFirstContent =>
      '-1 से 2147483647 के बीच की पूर्ण संख्या डालें।';

  @override
  String get groupPatienceSeconds => 'फिर से कोशिश करने की समय सीमा (सेकंड)';

  @override
  String get groupPatienceHelp =>
      'पहले से तय समय सीमा के लिए 0 और फिर से कोशिश बंद करने के लिए -1 डालें।';

  @override
  String get groupRoutingRules => 'रूटिंग नियम (JSON)';

  @override
  String get invalidGroupRoutingRules =>
      'नियमों की JSON सूची या rules सूची वाला JSON ऑब्जेक्ट डालें।';

  @override
  String get classifyTimeoutSeconds => 'वर्गीकरण की समय-सीमा (सेकंड)';

  @override
  String get classifyTimeoutHelp =>
      '1 से 60 सेकंड डालें, या डिफ़ॉल्ट 15 सेकंड के लिए 0 डालें।';

  @override
  String get defaultGroupPatienceHelp =>
      '60 सेकंड के लिए 0 और फिर से कोशिश बंद करने के लिए -1 डालें।';

  @override
  String get invalidGroupPatience => '-1 से 240 के बीच की पूर्ण संख्या डालें।';

  @override
  String get enableMember => 'सदस्य सक्रिय करें';

  @override
  String get disableMember => 'सदस्य निष्क्रिय करें';

  @override
  String get manualRouting => 'मैन्युअल चयन';

  @override
  String get selectMember => 'यह सदस्य चुनें';

  @override
  String get providerCatalogs => 'models.dev कैटलॉग आईडी (वैकल्पिक)';

  @override
  String get anthropicAuthHeader => 'Anthropic API कुंजी का हेडर';

  @override
  String get deepseekNativeFetch =>
      'वेब खोज के दौरान DeepSeek Flash को पेज खोलने दें';

  @override
  String get providerSearches =>
      'यह प्रदाता Messages या Responses पर वेब खोज का समर्थन करता है';

  @override
  String get automaticAuthHeader => 'स्वचालित चयन';

  @override
  String get autoGroups => 'अलग-अलग प्रदाताओं के समान मॉडल का समूह बनाएँ';

  @override
  String get restoreGroup => 'समूह बहाल करें';

  @override
  String get vertexProject => 'Vertex AI प्रोजेक्ट सेटिंग';

  @override
  String get cloudProjectId => 'Google Cloud प्रोजेक्ट आईडी';

  @override
  String get vertexLocation => 'Vertex AI क्षेत्र';

  @override
  String get googleCredentials => 'ADC फ़ाइल (वैकल्पिक)';

  @override
  String get impersonateAccount => 'जिस सेवा खाते का उपयोग करना है (वैकल्पिक)';

  @override
  String get models => 'मॉडल';

  @override
  String get modelCopied => 'मॉडल आईडी कॉपी की गई';

  @override
  String get noModelsFound => 'कोई मेल खाता मॉडल नहीं मिला';

  @override
  String get routingStrategy => 'रूटिंग रणनीति';

  @override
  String get listedOrder => 'सूची का क्रम';

  @override
  String get weightedOrder => 'भारित राउंड रॉबिन';

  @override
  String get quotaSoonest => 'सबसे पहले रीसेट होने वाला कोटा';

  @override
  String get quotaLeastUsed => 'सबसे कम उपयोग पहले';

  @override
  String get quotaPace => 'प्रति घंटे शेष साप्ताहिक कोटा';

  @override
  String get quotaPaceDrain =>
      'समाप्त होने वाला कोटा एक-एक खाते में पूरा उपयोग करें';

  @override
  String get routeReceiving => 'जवाब मिल रहा है';

  @override
  String get routeFirstToken => 'पहला टोकन';

  @override
  String get routeQueued => 'कतार में समय';

  @override
  String get routeTierAsked => 'अनुरोधित सेवा स्तर';

  @override
  String get routeTierSent => 'भेजा गया सेवा स्तर';

  @override
  String get sentModel => 'प्रदाता को भेजा गया मॉडल';

  @override
  String get listedModelId => 'कैटलॉग में मॉडल आईडी';

  @override
  String get modelApi => 'प्रदाता का API';

  @override
  String get modelSpeed => 'सेवा स्तर';

  @override
  String get inheritTier => 'डिफ़ॉल्ट सेवा स्तर अपनाएँ';

  @override
  String get offerFast => 'क्लाइंट को Fast का विकल्प दें';

  @override
  String get offerFastHelp =>
      'उन रिले के लिए जो Fast का समर्थन करते हैं लेकिन इसे कैटलॉग में नहीं दिखाते। डिफ़ॉल्ट स्तर वही रहेगा।';

  @override
  String get clientSpeeds => 'क्लाइंट के अनुसार स्तर';

  @override
  String get memberSpeeds => 'सदस्य के अनुसार स्तर';

  @override
  String get tierUnavailable => 'इस API के साथ उपलब्ध नहीं है';

  @override
  String get listedModelIdHelp =>
      'क्लाइंट और रूटिंग समूह इस आईडी का उपयोग करते हैं। प्रदाता की मूल आईडी वापस पाने के लिए इसे खाली करें।';

  @override
  String get sentModelHelp =>
      'कैटलॉग के मॉडल आईडी के लिए * का उपयोग करें। डिफ़ॉल्ट मान पाने के लिए फ़ील्ड खाली छोड़ें। यह Chat, Responses और Messages के साथ टोकन गणना पर भी लागू होता है।';

  @override
  String get usageCredits => 'खर्च हुए क्रेडिट';

  @override
  String get usageWebSearches => 'वेब खोजें';

  @override
  String get usagePageReads => 'पढ़े गए पेज';

  @override
  String get creditRate => 'प्रति अनुरोध क्रेडिट';

  @override
  String get routeTierServed => 'बताया गया सेवा स्तर';

  @override
  String get routeUpstreamStop => 'प्रदाता के रुकने का कारण';

  @override
  String get routeCheap => 'सबसे कम निर्धारित कीमत';

  @override
  String get keyRoutingFollow => 'समूह की रणनीति अपनाएँ';

  @override
  String get quotaDrain => 'बारी-बारी से हर खाते का कोटा पूरा इस्तेमाल करें';

  @override
  String get routeFree => 'पहले मुफ़्त मॉडल, फिर सूची का क्रम';

  @override
  String get routeExpiring =>
      'पहले जल्द समाप्त होने वाला मुफ़्त कोटा, फिर अगला रीसेट';

  @override
  String get routeFreeCheap =>
      'पहले जल्द समाप्त होने वाला मुफ़्त कोटा, फिर सबसे कम कीमत';

  @override
  String get routeSmall => 'अनुरोध के लिए सबसे छोटा उपयुक्त संदर्भ';

  @override
  String get routeFast => 'हाल की सबसे तेज़ स्ट्रीम';

  @override
  String get accountFirst => 'खातों की सूची में सबसे ऊपर रखें';

  @override
  String get accountCap => 'कोटा उपयोग की अधिकतम सीमा';

  @override
  String get accountExcluded => 'बाहर रखी गई मॉडल आईडी, प्रति पंक्ति एक';

  @override
  String get accountPool => 'प्लगइन के सभी खातों की सेटिंग';

  @override
  String get accountAffinity => 'सत्र के लिए खाता चयन';

  @override
  String get accountPrefer => 'पिछले खाते को प्राथमिकता दें';

  @override
  String get accountSession => 'नए सत्रों को बाँटें';

  @override
  String get accountStrict => 'वही खाता इस्तेमाल करें या त्रुटि लौटाएँ';

  @override
  String get reportedTokens => 'रिपोर्ट किए गए टोकन';

  @override
  String get modelProfiles => 'क्लाइंट मॉडल प्रोफ़ाइल';

  @override
  String get syncProfiles => 'मॉडल प्रोफ़ाइल सिंक करें';

  @override
  String get syncProviders => 'प्रदाता सिंक करें';

  @override
  String get syncProvidersHelp =>
      'HTTPS API पते और मॉडल कैटलॉग सिंक करें। नए प्रदाता शुरू में बंद रहते हैं। कुंजियाँ और साइन-इन इसी डिवाइस पर रहते हैं। दूसरे डिवाइस पर पता बदलने या प्रदाता हटाने से यहाँ की सेटिंग नहीं बदलती।';

  @override
  String get syncProvidersSkipped =>
      'स्थानीय, असंगत या किसी एक डिवाइस से हटाए गए प्रदाता छोड़ दिए गए';

  @override
  String get syncSettings => 'गेटवे सेटिंग सिंक करें';

  @override
  String get syncAgents => 'मौजूदा मॉडल सिंक करें';

  @override
  String get syncAgentsHelp =>
      'कनेक्ट किए गए क्लाइंट के चुने हुए मॉडल और समर्थित तर्क स्तर को सिंक करें। लागू करने से पहले बदलाव देखें। खाते और सहेजी गई मॉडल सूचियाँ अलग रखी जाती हैं।';

  @override
  String get syncAgentsSkipped =>
      'निजी या अनुपलब्ध चयन वाले क्लाइंट छोड़ दिए गए';

  @override
  String get syncAgentFiles => 'क्लाइंट की प्राथमिकताएँ सिंक करें';

  @override
  String get syncAgentFilesHelp =>
      'Claude Code, Codex और Pi की मौजूदा सेटिंग में समर्थित प्राथमिकताएँ मिलाएँ। अनुमतियों और सैंडबॉक्स में बदलाव लागू करने से पहले उनकी समीक्षा करें। शेड्यूल किया गया सिंक इन बदलावों को छोड़ देता है। खाते और मॉडल इसी डिवाइस पर रहते हैं।';

  @override
  String get syncAgentFilesSkipped => 'छोड़ी गई फ़ाइलें और प्राथमिकताएँ';

  @override
  String get geminiGatewayHelp =>
      'इस मॉडल को agent gemini --saved के लिए सहेजें। गेटवे एक अलग Gemini CLI प्रोफ़ाइल का उपयोग करता है। आपकी Google साइन-इन सेटिंग सुरक्षित रहती हैं।';

  @override
  String get agyGatewayHelp =>
      'इस मॉडल को agent agy --saved के लिए सहेजें। अपने Google खाते का उपयोग करने के लिए बिना विकल्प के agent agy चलाएँ। Antigravity CLI की सेटिंग इसी डिवाइस पर रहती हैं।';

  @override
  String get agySubagent => 'सबएजेंट का मॉडल';

  @override
  String get agyFastTools => 'वर्कस्पेस के बैच टूल';

  @override
  String get agyFastToolsHelp =>
      'भरोसेमंद प्रोजेक्ट के लिए। Antigravity CLI और डेस्कटॉप ऐप फ़ाइलें खोज, पढ़ और बदल सकते हैं, शेल कमांड चला सकते हैं और नए सत्रों में प्रोजेक्ट का सारांश जोड़ सकते हैं। बदलाव के बाद Antigravity फिर से शुरू करें।';

  @override
  String get agyRequestedModel => 'agy का अनुरोधित मॉडल इस्तेमाल करें';

  @override
  String get agySubagentHelp =>
      'सबएजेंट, स्वार्म वर्कर और मुख्य सत्र के बिल्ट-इन Gemini मॉडल के अनुरोध इस रूट पर भेजे जाते हैं। रूट उपलब्ध न होने या कुंजी को अनुमति न मिलने पर मूल अनुरोध वाला मॉडल इस्तेमाल होता है।';

  @override
  String get syncSettingsHelp =>
      'रूटिंग टाइमआउट, मीडिया मॉडल और खोज की प्राथमिकताएँ सिंक करें। क्रेडेंशियल, नेटवर्क ऐक्सेस और निजता सेटिंग इसी डिवाइस पर रहती हैं।';

  @override
  String get searchFallbacks => 'वैकल्पिक खोज प्रदाता और मॉडल';

  @override
  String get modelProfileName => 'प्रोफ़ाइल का नाम';

  @override
  String get modelProfileHelp =>
      'हर क्लाइंट के लिए सूची चुनें। जहाँ समर्थित है, पहला मॉडल डिफ़ॉल्ट होगा। प्रोफ़ाइल लागू करने पर चुने गए क्लाइंट की कॉन्फ़िगरेशन फ़ाइलें अपडेट होंगी।';

  @override
  String get applyModelProfile => 'प्रोफ़ाइल लागू करें';

  @override
  String get tokenInput => 'इनपुट';

  @override
  String get tokenOutput => 'आउटपुट';

  @override
  String get tokenCache => 'कैश पढ़ना / लिखना';

  @override
  String get tokenRates => 'प्रति दस लाख टोकन की कीमत (USD)';

  @override
  String get modelLimits => 'मॉडल सेटिंग';

  @override
  String get contextWindow => 'संदर्भ विंडो';

  @override
  String get outputLimit => 'अधिकतम आउटपुट टोकन';

  @override
  String get limitHelp =>
      'टोकन की संख्या 128k या 1m जैसे प्रारूप में दर्ज करें। डिफ़ॉल्ट के लिए फ़ील्ड खाली छोड़ें।';

  @override
  String get invalidLimit => '1 से 4,294,967,295 के बीच टोकन संख्या दर्ज करें।';

  @override
  String get usageAlias => 'उपयोग का उपनाम';

  @override
  String get usageAliasHelp =>
      'हर प्रदाता के लिए इस मॉडल आईडी के अंतर्गत उपयोग जोड़ें। हर अनुरोध की अपनी दर बनी रहती है। उपनाम हटाने के लिए फ़ील्ड खाली करें।';

  @override
  String get largestWindow => 'सदस्यों की सबसे बड़ी विंडो';

  @override
  String get smallestWindow => 'सदस्यों की सबसे छोटी विंडो';

  @override
  String get fixedWindow => 'कस्टम विंडो';

  @override
  String get compactAt => 'संक्षिप्त करने की सीमा (टोकन)';

  @override
  String get longConversations => 'लंबी बातचीत';

  @override
  String get compactHelp =>
      'मॉडल, प्रदाता और समूह की सीमाओं को प्राथमिकता मिलती है। साझा स्वचालित नीति में Grok Build अपनी डिफ़ॉल्ट सेटिंग का उपयोग करता है। फ़ाइलें अपडेट करने के लिए प्रोफ़ाइल फिर से लागू करें।';

  @override
  String get compactPolicy => 'संक्षिप्त करने की नीति';

  @override
  String get sharedPolicy => 'साझा नीति';

  @override
  String get compactPercent => 'संक्षिप्त करने से पहले विंडो का उपयोग (%)';

  @override
  String get percentRange => '1 से 100 तक कोई पूर्णांक डालें।';

  @override
  String get defaultWindow => 'कैटलॉग की डिफ़ॉल्ट विंडो';

  @override
  String get fullWindow => 'पूरी उपलब्ध विंडो';

  @override
  String get clientWindows => 'क्लाइंट की संदर्भ विंडो';

  @override
  String get clientWindowsHelp =>
      'हर क्लाइंट में दिखने वाली विंडो सेट करें। डिफ़ॉल्ट के लिए फ़ील्ड खाली छोड़ें। फ़ाइलें अपडेट करने के लिए सहेजी गई प्रोफ़ाइल फिर से लागू करें।';

  @override
  String get catalogRates => 'कैटलॉग की दरें';

  @override
  String get otelExport => 'OTLP निर्यात';

  @override
  String get gatewayKeys => 'गेटवे कुंजियाँ';

  @override
  String get keyAdd => 'कुंजी जोड़ें';

  @override
  String get keyGroups => 'खाता समूह';

  @override
  String get keyGroupExport => 'एन्क्रिप्ट किया गया बैकअप निर्यात करें';

  @override
  String get keyGroupImport => 'एन्क्रिप्ट किया गया बैकअप आयात करें';

  @override
  String get keyGroupSync => 'खाता समूह सिंक करें';

  @override
  String get keyGroupLocal => 'इस डिवाइस पर बदलाव';

  @override
  String get keyGroupRemote => 'रिमोट स्टोरेज में बदलाव';

  @override
  String get keyGroupUnchanged => 'कोई बदलाव नहीं';

  @override
  String routeServedModel(String model) {
    return 'रिपोर्ट किया गया मॉडल $model';
  }

  @override
  String get keyAddGroup => 'खाता समूह जोड़ें';

  @override
  String get keyShareQuotas => 'स्थानीय कोटा जाँच की अनुमति दें';

  @override
  String get keyShareMemory =>
      'MCP के ज़रिए साझा मेमोरी पढ़ने और लिखने की अनुमति दें';

  @override
  String get keyChatOnly => 'केवल चैट मॉडल दिखाएँ';

  @override
  String get shareLan => 'स्थानीय नेटवर्क पर साझा करें';

  @override
  String get keyAdmin => 'गेटवे प्रबंधन';

  @override
  String get keyAdminLocal => 'केवल यह कंप्यूटर';

  @override
  String get keyAdminAny => 'यह कंप्यूटर और साझा नेटवर्क';

  @override
  String get keyAdminHelp =>
      'व्यवस्थापक कुंजियाँ जारी कर सकते हैं, बजट बदल सकते हैं और रूटिंग व खाता समूहों को संपादित कर सकते हैं।';

  @override
  String get keyReadOnly => 'केवल पढ़ने की अनुमति';

  @override
  String get keyReadOnlyHelp =>
      'केवल उपयोग, सीमाएँ और अधिकृत कोटा व गतिविधियाँ देख सकते हैं। इसे चालू करने पर प्रबंधन और कुंजियाँ जारी करने के अधिकार हट जाते हैं।';

  @override
  String get keyFollow => 'गेटवे की सेटिंग इस्तेमाल करें';

  @override
  String get keyServiceTier => 'OpenAI सेवा स्तर';

  @override
  String get keyTierFollow => 'अनुरोध में दिया गया स्तर इस्तेमाल करें';

  @override
  String get keyTierStandard => 'मानक';

  @override
  String get keyAliases => 'मॉडल के उपनाम';

  @override
  String get keyAliasesHelp =>
      'इस कुंजी के लिए किसी मॉडल या समूह को नाम दें। अनुमतियाँ और बजट मूल लक्ष्य पर ही लागू होते हैं।';

  @override
  String get keyAliasAdd => 'नाम देने के लिए मॉडल या समूह चुनें';

  @override
  String get keyAliasName => 'क्लाइंट को दिखने वाला नाम';

  @override
  String get keyAliasInvalid =>
      'अनुमत लक्ष्य और 120 बाइट तक का अनोखा नाम चुनें। स्पेस या पैटर्न का इस्तेमाल न करें।';

  @override
  String get keyConcurrency => 'एक साथ चलने वाले अनुरोध';

  @override
  String get providerLimits => 'अनुरोध सीमाएँ';

  @override
  String get providerLimitsHelp =>
      'हर खाते या API कुंजी की सीमा उसके सभी मॉडल साझा करते हैं। खाली छोड़ने पर प्लगइन के डिफ़ॉल्ट मान उपलब्ध होने पर लागू होंगे। सीमा हटाने के लिए 0 लिखें।';

  @override
  String get providerRpm => 'प्रति मिनट अनुरोध';

  @override
  String get providerActiveAccounts => 'एक साथ सक्रिय खाते';

  @override
  String get providerQueueSize => 'कतार में अनुरोध';

  @override
  String get providerQueueWait => 'अधिकतम प्रतीक्षा (सेकंड)';

  @override
  String get providerOverridesHelp =>
      'हर खाते या कुंजी के लिए एक साथ चलने वाले अनुरोध तय करें। प्रदाता की सीमा अपनाने के लिए खाली छोड़ें या सीमा हटाने के लिए 0 लिखें।';

  @override
  String get keyConcurrencyHelp =>
      '1–1000 दर्ज करें या सीमा हटाने के लिए खाली छोड़ें। किसी जवाब के पूरा होने तक अतिरिक्त अनुरोध क्रम से प्रतीक्षा करते हैं।';

  @override
  String get keySessions => 'सक्रिय बातचीत';

  @override
  String get keySessionsHelp =>
      '1–1000 दर्ज करें या सीमा हटाने के लिए खाली छोड़ें। सीमा पूरी होने पर भी मौजूदा बातचीत जारी रह सकती है। 30 मिनट की निष्क्रियता के बाद जगह खाली हो जाती है।';

  @override
  String get keyTemporary => 'अस्थायी कुंजी';

  @override
  String get keyMinutes => 'वैधता मिनटों में (1–43,200)';

  @override
  String get keyExpiry => 'समाप्ति';

  @override
  String get keyParent => 'जारी करने वाली कुंजी';

  @override
  String get keyIssuer => 'अस्थायी कुंजियाँ जारी करने की अनुमति दें';

  @override
  String get keyIssuerHelp =>
      'अस्थायी कुंजियों को जारी करने वाली कुंजी की अनुमतियाँ मिलती हैं और वे उसी का बजट साझा करती हैं। अतिरिक्त सीमाएँ हर कुंजी पर अलग से लागू होती हैं।';

  @override
  String get shareLanHelp =>
      'सभी इंटरफ़ेस पर HTTP अनुरोध स्वीकार करें। रिमोट क्लाइंट को नाम वाली गेटवे कुंजी चाहिए।';

  @override
  String get allowedIps =>
      'अनुमत IP या CIDR रेंज, हर पंक्ति में एक (खाली होने पर सभी को अनुमति)';

  @override
  String get keyExclude => 'अगला चयन बाहर रखें';

  @override
  String get keyNoModels => 'सभी मॉडल ब्लॉक करें';

  @override
  String get keyNoMcp => 'सभी MCP सर्वर रोकें';

  @override
  String get mcpRouterHelp =>
      'प्रमाणित क्लाइंट लाइब्रेरी के टूल और स्थानीय कमांड चला सकते हैं। हर कुंजी की पहुँच सीमित करें। सहेजने पर समर्थित प्रोजेक्ट की सेटिंग अपने आप अपडेट होती है। रूटिंग के लिए तय पोर्ट चाहिए।';

  @override
  String get keyLimits => 'उपयोग की सीमाएँ';

  @override
  String get keyResetLimit => 'उपयोग रीसेट करें';

  @override
  String get keyAddLimit => 'सीमा जोड़ें';

  @override
  String keyReserved(String amount) {
    return 'आरक्षित $amount';
  }

  @override
  String get keyAccountWindow => 'खाते की कोटा अवधि';

  @override
  String get keyCustom => 'मौजूदा क्लाइंट कुंजी (वैकल्पिक)';

  @override
  String get keyCustomHelp =>
      'नई कुंजी के लिए खाली छोड़ें। 8 से 256 प्रिंट करने योग्य ASCII वर्ण डालें। स्पेस और sk-forge- उपसर्ग का उपयोग न करें।';

  @override
  String get keyCountCache => 'कैश से पढ़े टोकन गिनें';

  @override
  String get keyPeriodHelp =>
      'अवधि चुनें या घंटे (5h) या दिन (10d) डालें। टोकन, लागत या दोनों की सीमा तय करें। सभी सक्रिय सीमाएँ लागू होंगी।';

  @override
  String get keyRename => 'नाम बदलें';

  @override
  String get rotateKey => 'कुंजी बदलें';

  @override
  String get rotateKeyHelp => 'पुरानी कुंजी नए अनुरोधों के लिए काम नहीं करेगी।';

  @override
  String get keyAccounts => 'अनुमत खाते';

  @override
  String get keyAll => 'कोई सीमा नहीं';

  @override
  String get keyOnce => 'कुंजी अभी कॉपी करें। यह केवल एक बार दिखेगी।';

  @override
  String get keyScopeHelp =>
      'खाली सूची सभी को अनुमति देती है। समूह का उपयोग उसी समूह के ज़रिए किया जा सकता है। वैकल्पिक रूट पर भी खाते की पाबंदियाँ लागू होती हैं।';

  @override
  String get otelHelp =>
      'कलेक्टर को अनुरोध का समय, मॉडल और प्रदाता के आईडी, क्लाइंट का प्रकार, स्थिति, टोकन की संख्या और अनुमानित लागत भेजें। प्रॉम्प्ट, जवाब, सत्र आईडी और खाते के नाम इसी डिवाइस पर रहते हैं।';

  @override
  String get otelEndpoint => 'कलेक्टर का मूल URL';

  @override
  String get otelInvalid =>
      'बिना लॉगिन विवरण, क्वेरी या फ़्रैगमेंट वाला HTTP या HTTPS URL डालें।';

  @override
  String get otelMetrics => 'विलंब और टोकन के हिस्टोग्राम निर्यात करें';

  @override
  String get otelFailures => 'अधूरे OTLP निर्यात';

  @override
  String get cacheReadPrice => 'कैश पढ़ना';

  @override
  String get cacheWritePrice => 'कैश लिखना';

  @override
  String get cacheWriteHour => 'कैश में लिखना (1 घंटा)';

  @override
  String get contextRate => 'लंबे संदर्भ का मूल्य';

  @override
  String get contextAbove => 'इनपुट टोकन की संख्या इससे अधिक हो';

  @override
  String get invalidPriceThreshold =>
      'ऐसा धनात्मक पूर्णांक दर्ज करें जो किसी दूसरे स्तर में इस्तेमाल न हुआ हो।';

  @override
  String get priceStart => 'शुरुआत';

  @override
  String get priceEnd => 'समाप्ति';

  @override
  String get priceMultiplier => 'मूल्य गुणक';

  @override
  String get priceWindow => 'दर की अवधि (UTC)';

  @override
  String get priceWindowHelp =>
      'पहली लागू अवधि का गुणक प्रदाता की दर पर लगता है। सभी दिन या मॉडल शामिल करने के लिए खाली छोड़ें। आधी रात के बाद तक चलने वाली अवधि का दिन उसके आरंभ से तय होता है।';

  @override
  String get tokenReasoning => 'तर्क';

  @override
  String get estimatedCost => 'अनुमानित लागत';

  @override
  String get usageBreakdown => 'उपयोग का विवरण';

  @override
  String get bySession => 'सत्र के अनुसार';

  @override
  String get byAccount => 'प्रदाता और खाते के अनुसार';

  @override
  String get byModel => 'मॉडल के अनुसार';

  @override
  String get contextUsed => 'प्रयुक्त संदर्भ';

  @override
  String get affinityDefault => 'प्रदाता की सेटिंग का उपयोग करें';

  @override
  String get affinityTurn => 'एक चरण के लिए रूट बनाए रखें';

  @override
  String get affinityStrict => 'रूट बनाए रखें या त्रुटि लौटाएँ';

  @override
  String get usageHistory => 'स्थानीय उपयोग इतिहास';

  @override
  String get syncUsage => 'उपयोग सिंक करें';

  @override
  String get syncUsageHelp =>
      'पहले स्थानीय उपयोग इतिहास चालू करें। WebDAV या S3 में एन्क्रिप्ट की गई दैनिक फ़ाइलें 90 दिन तक रहती हैं। API प्रदाता, मॉडल, क्लाइंट के नाम, समय, स्थिति, टोकन संख्या, लागत और कोटा साझा होते हैं। निजी सदस्यताएँ, प्रॉम्प्ट, कुंजियाँ और सत्र इसी डिवाइस पर रहते हैं।';

  @override
  String get sharedUsage => 'सभी डिवाइस का उपयोग';

  @override
  String get byDevice => 'डिवाइस के अनुसार';

  @override
  String get thisDevice => 'यह डिवाइस';

  @override
  String get quotaHistory => 'कोटा इतिहास';

  @override
  String get noQuotaHistory => 'पिछले 45 दिनों में कोई कोटा रिकॉर्ड नहीं है।';

  @override
  String get usageHistoryHelp =>
      'अनुरोध मेटाडेटा और टोकन गणना 30 दिन तक सहेजें। सत्र आईडी का केवल हैश रखा जाता है।';

  @override
  String usageDays(int days) {
    return 'पिछले $days दिन';
  }

  @override
  String usageCounts(int requests, int retried, int failed, int cancelled) {
    return '$requests अनुरोध · $retried पुनः प्रयास में सफल · $failed विफल · $cancelled रद्द';
  }

  @override
  String get usageIncomplete => 'अनुपलब्ध या अपठनीय रिकॉर्ड';

  @override
  String get usageOther => 'अन्य प्रविष्टियाँ';

  @override
  String routeBodyError(String kind) {
    String _temp0 = intl.Intl.selectLogic(kind, {
      'cancelled': 'उत्तर रद्द किया गया',
      'incomplete': 'अधूरा उत्तर',
      'other': 'उत्तर विफल',
    });
    return '$_temp0';
  }

  @override
  String get byProviderKey => 'प्रदाता कुंजी के अनुसार';

  @override
  String get byDay => 'दिन के अनुसार';

  @override
  String get restoreRedactions =>
      'जवाबों और टूल के आर्ग्युमेंट में छिपाए गए मान बहाल करें';

  @override
  String get memberWeight => 'सदस्य का भार';

  @override
  String get invalidWeight => '1 से 1000 तक की पूर्ण संख्या दर्ज करें।';

  @override
  String get providers => 'प्रदाता';

  @override
  String get routes => 'रूट';

  @override
  String get groups => 'रूट समूह';

  @override
  String get gateway => 'गेटवे';

  @override
  String get language => 'भाषा';

  @override
  String get systemLanguage => 'सिस्टम की भाषा';

  @override
  String confirmRemove(String value) {
    return '$value हटाएँ?';
  }

  @override
  String get cancel => 'रद्द करें';

  @override
  String get remove => 'हटाएँ';

  @override
  String get save => 'सहेजें';

  @override
  String get webLogin => 'वेब साइन-इन';

  @override
  String get webSignOut => 'साइन आउट करें';

  @override
  String get webSwitchAccount => 'खाता बदलें';

  @override
  String get loginHelp => 'Chrome में साइन इन करें, फिर यहाँ उसकी पुष्टि करें।';

  @override
  String get doubaoLoginHelp =>
      'Chrome में Doubao में साइन इन करें और यहाँ पुष्टि करें। Chrome का सत्र पृष्ठभूमि में खुला रहेगा।';

  @override
  String get doubaoLoginVerified =>
      'Doubao में साइन-इन की पुष्टि हुई। Chrome का सत्र पृष्ठभूमि में चल रहा है।';

  @override
  String get closeLogin => 'साइन-इन की पुष्टि करें';

  @override
  String get webLoginVerified => 'वेब साइन-इन की पुष्टि हुई';

  @override
  String webLoginCatalogWarning(String reason) {
    return 'साइन-इन की पुष्टि हुई। मॉडल सूची अपडेट नहीं हो सकी: $reason';
  }

  @override
  String get chatgptSubscription => 'ChatGPT सदस्यता · Codex';

  @override
  String get chatgptSubscriptionHelp =>
      'इस डिवाइस पर ChatGPT का उपयोग करने के लिए Codex से साइन इन करें। नाम वाली गेटवे कुंजियाँ इस खाते का उपयोग नहीं कर सकतीं।';

  @override
  String get chatgptConnect => 'ChatGPT कनेक्ट करें';

  @override
  String get codexLocalFound => 'Codex में ChatGPT साइन-इन मिला';

  @override
  String get codexLocalAdd => 'मौजूदा सदस्यता जोड़ें';

  @override
  String get codexLocalLinked => 'स्थानीय Codex से कनेक्ट है';

  @override
  String get codexLocalHelp =>
      'सिर्फ़ स्थानीय स्वामी Codex का ChatGPT कोटा इस्तेमाल कर सकता है। डिस्कनेक्ट करने पर भी Codex में साइन-इन बना रहेगा।';

  @override
  String get codexLocalUnavailable =>
      'लिंक किया हुआ खाता बदल गया है या साइन आउट हो गया है। Codex में दोबारा साइन इन करें या मौजूदा खाता जोड़ने के लिए डिस्कनेक्ट करें।';

  @override
  String get codexLocalMissing =>
      'ChatGPT साइन-इन नहीं मिला। Codex में साइन इन करके फिर लोड करें या यहाँ अलग से साइन इन करें।';

  @override
  String get codexLocalCheckFailed =>
      'Codex साइन-इन जाँचा नहीं जा सका। फिर लोड करें या यहाँ अलग से साइन इन करें।';

  @override
  String get chatgptConnected =>
      'स्थानीय Codex प्रोफ़ाइल सेट है। पहुँच जाँचने के लिए मॉडल सूची रीफ़्रेश करें।';

  @override
  String get chatgptDeviceHelp =>
      'किसी भरोसेमंद डिवाइस पर सत्यापन लिंक खोलें और एक बार इस्तेमाल होने वाला यह कोड डालें। Crabforge अपने आप साइन इन का पता लगाएगा।';

  @override
  String get chatgptBrowserHelp =>
      'OpenAI की वेबसाइट पर साइन इन पूरा करें। Crabforge अपने आप इसका पता लगाएगा।';

  @override
  String get chatgptUseDeviceCode => 'डिवाइस कोड इस्तेमाल करें';

  @override
  String get chatgptOpenVerification => 'OpenAI साइन इन खोलें';

  @override
  String get antigravitySubscriptionHelp =>
      'आधिकारिक CLI में अपने Google खाते का उपयोग करें। गेटवे मॉडल के लिए त्वरित सेटअप में Antigravity CLI चुनें।';

  @override
  String get agyDisconnectProfile => 'पिछली प्रोफ़ाइल से साइन आउट करें';

  @override
  String get planConsole => 'सदस्यता कंसोल खोलें';

  @override
  String get chatgptCopyUrl => 'सत्यापन लिंक कॉपी करें';

  @override
  String get chatgptCopyCode => 'डिवाइस कोड कॉपी करें';

  @override
  String get chatgptDisconnect => 'साइन आउट करें';

  @override
  String get mcpAddExecutable => 'नेटिव एक्ज़ीक्यूटेबल फ़ाइल जोड़ें';

  @override
  String get duplicateGroup => 'यह समूह आईडी पहले से मौजूद है।';

  @override
  String get addProvider => 'प्रदाता जोड़ें';

  @override
  String get newGroup => 'नया समूह';

  @override
  String get routingTemplates => 'रूटिंग टेम्प्लेट';

  @override
  String get templateHelp =>
      'सदस्य, रणनीति, नियम या वर्गीकरण मॉडल बदलने तक समूह कैटलॉग के साथ अपडेट होता रहेगा।';

  @override
  String get templateName => 'समूह का नाम (वैकल्पिक)';

  @override
  String get templateClassifier => 'वर्गीकरण मॉडल';

  @override
  String get templateSmart => 'काम की जटिलता के अनुसार मॉडल चुनें';

  @override
  String get templateThrifty =>
      'पहले किफ़ायती मॉडल आज़माएँ, अधिक तर्क की ज़रूरत पर मॉडल बदलें';

  @override
  String get templateSteady => 'विफल होने पर दूसरा प्रदाता आज़माएँ';

  @override
  String get templatePlan => 'पहले सदस्यता और टोकन प्लान इस्तेमाल करें';

  @override
  String get templateFast => 'पहले सबसे तेज़ प्रदाता आज़माएँ';

  @override
  String get templateEven => 'एक ही मॉडल के प्रदाता बारी-बारी से चुनें';

  @override
  String get templateNeedsProviders =>
      'कम से कम दो प्रदाताओं के चैट मॉडल जोड़ें।';

  @override
  String get templateNeedsCheap => 'कम लागत वाला चैट मॉडल जोड़ें।';

  @override
  String get templateNeedsPlan => 'सदस्यता या टोकन प्लान जोड़ें।';

  @override
  String get templateNeedsClassifier =>
      'वर्गीकरण का समर्थन करने वाला मॉडल जोड़ें।';

  @override
  String get stopToEdit => 'सेटिंग बदलने के लिए गेटवे रोकें।';

  @override
  String get reload => 'फिर लोड करें';

  @override
  String get reloadConfig => 'सेटिंग फिर लोड करें';

  @override
  String providerCount(int count) {
    return 'प्रदाता: $count';
  }

  @override
  String presetCount(int count) {
    return '$count API प्रीसेट में से चुनें या अपना बेस URL दर्ज करें।';
  }

  @override
  String get providerHelp =>
      'क्लाइंट अनुरोध चालू करने के लिए अपस्ट्रीम URL और मॉडल आईडी जोड़ें।';

  @override
  String get providerPresets => 'API प्रदाता';

  @override
  String get searchProviders => 'कॉन्फ़िगर किए गए प्रदाता खोजें';

  @override
  String get noMatchingProviders =>
      'खोज से मेल खाने वाला कोई प्रदाता नहीं मिला।';

  @override
  String providerModelCount(int count) {
    return '$count मॉडल';
  }

  @override
  String providerRouting(String id) {
    return 'अनुरोधों को $id के ज़रिए भेजें';
  }

  @override
  String get webVerifiedStatus => 'साइन इन सत्यापित';

  @override
  String get removeProvider => 'प्रदाता हटाएँ';

  @override
  String get webProviders => 'ब्राउज़र प्रॉक्सी';

  @override
  String get directApi => 'सीधा API एक्सेस';

  @override
  String get directApiHelp =>
      'सामान्य गेटवे अनुरोधों के लिए प्रदाता के प्रकाशित API का उपयोग करें। API क्रेडेंशियल और बिलिंग वेब खाते से अलग प्रबंधित होते हैं।';

  @override
  String get webHelp =>
      'Chrome और उससे मेल खाता ChromeDriver इंस्टॉल करें। साइट जोड़ें और साइन-इन की पुष्टि करें, फिर गेटवे से बेस URL और कुंजी कॉपी करें।';

  @override
  String get webPendingAuthorization =>
      'Doubao, Qwen और Tencent Yuanbao के वेब संस्करणों को जोड़ने के लिए उनके प्रदाताओं की अनुमति चाहिए।';

  @override
  String get doubaoBrand => 'Doubao';

  @override
  String get qwenBrand => 'Qwen';

  @override
  String get yuanbaoBrand => 'Tencent Yuanbao';

  @override
  String openOfficialWebSite(String site) {
    return '$site की वेबसाइट खोलें';
  }

  @override
  String get webApiBase => 'ब्राउज़र प्रॉक्सी का बेस URL';

  @override
  String get copyWebApiBase => 'ब्राउज़र प्रॉक्सी का बेस URL कॉपी करें';

  @override
  String get importOfflineModel => 'GGUF मॉडल इंपोर्ट करें';

  @override
  String get localAgent => 'स्थानीय एजेंट';

  @override
  String get localAgentSetup =>
      'इस सत्र में एजेंट जिन स्किल या फ़ोल्डर को पढ़ सकता है, उन्हें चुनें।';

  @override
  String get localAgentFolder => 'सिर्फ़ पढ़ने के लिए फ़ोल्डर चुनें';

  @override
  String get localAgentSkillLabel => 'स्किल';

  @override
  String get localAgentBegin => 'सत्र शुरू करें';

  @override
  String get localAgentReset => 'नया सत्र';

  @override
  String get localAgentPrompt => 'स्थानीय एजेंट को संदेश भेजें';

  @override
  String get localAgentWebModel => 'वेब पर सलाह के लिए मॉडल';

  @override
  String get localAgentWebPrimaryHelp =>
      'इस वेबसाइट को बातचीत और नीचे आपकी अनुमति वाली फ़ाइलों और स्किल के नतीजे मिल सकते हैं।';

  @override
  String get localAgentWebOff => 'बंद';

  @override
  String get localAgentWebHelp =>
      'चुनी गई वेबसाइट पर सिर्फ़ अपना सवाल भेजने के लिए संदेश की शुरुआत /web से करें।';

  @override
  String get localAgentWebHint => '/web आपका सवाल';

  @override
  String get agentReview => 'वेब समीक्षा';

  @override
  String get agentReviewGoal => 'समीक्षा का लक्ष्य';

  @override
  String get agentReviewExcerpt => 'कोड अंश';

  @override
  String get agentReviewFormat => 'उत्तर का प्रारूप (वैकल्पिक)';

  @override
  String get agentReviewPrivacy =>
      'कॉपी करने से पहले छिपाई गई जानकारी की जाँच करें और अनुरोध अपने ब्राउज़र में भेजें। ब्राउज़र की लॉगिन जानकारी नहीं पढ़ी जाती।';

  @override
  String get agentReviewCopy => 'अनुरोध कॉपी करें';

  @override
  String get agentReviewReply => 'वेब उत्तर पेस्ट करें';

  @override
  String get agentReviewImport => 'आयात कर जारी रखें';

  @override
  String get agentReviewSkip => 'वेब समीक्षा छोड़ें';

  @override
  String get agentReviewDiscard => 'समीक्षा हटाएँ';

  @override
  String get agentReviewPause => 'रोकें';

  @override
  String get agentReviewResume => 'मॉडल पर फिर कोशिश करें';

  @override
  String get agentReviewSaved =>
      'उत्तर स्थानीय रूप से सहेजा गया। दोबारा कोशिश करने पर फिर शुल्क लग सकता है।';

  @override
  String get agentReviewContext =>
      'इस डिवाइस पर एन्क्रिप्ट किया गया। जारी रखने पर चुने गए मॉडल को अनुरोध और सत्र का संदर्भ मिलेगा।';

  @override
  String get localAgentSend => 'भेजें';

  @override
  String get localAgentStop => 'जवाब रोकें';

  @override
  String get localAgentOutputLimit => 'मॉडल की आउटपुट सीमा पूरी हो गई है।';

  @override
  String get localAgentYou => 'आप';

  @override
  String get localAgentClose => 'सत्र बंद करें';

  @override
  String get offlineModelId => 'मॉडल आईडी';

  @override
  String webSite(String value) {
    return '$value वेब';
  }

  @override
  String get groupNeedsProvider =>
      'रूट समूह बनाने से पहले प्रदाता और मॉडल जोड़ें।';

  @override
  String get groupHelp =>
      'सदस्य प्राथमिकता क्रम में जोड़ें। दर सीमा या सर्वर त्रुटि पर गेटवे अगला सदस्य आज़माता है।';

  @override
  String get removeGroup => 'समूह हटाएँ';

  @override
  String recentAttempts(int count) {
    return 'हाल के अपस्ट्रीम प्रयास: $count';
  }

  @override
  String get historyLimit => 'वर्तमान गेटवे प्रक्रिया · नवीनतम 128 प्रयास';

  @override
  String get routeAwaiting => 'प्रदाता के जवाब का इंतज़ार है';

  @override
  String get routeCancelled => 'जवाब मिलने से पहले रद्द किया गया';

  @override
  String get routeUnknownClient => 'अज्ञात क्लाइंट';

  @override
  String routeElapsed(int milliseconds) {
    return '$milliseconds मि.से.';
  }

  @override
  String get waiting => 'क्लाइंट अनुरोध की प्रतीक्षा है।';

  @override
  String get historyHelp => 'रूट इतिहास देखने के लिए गेटवे शुरू करें।';

  @override
  String get running => 'गेटवे चालू है';

  @override
  String get stopped => 'गेटवे रुका हुआ है';

  @override
  String get stop => 'गेटवे रोकें';

  @override
  String get start => 'गेटवे शुरू करें';

  @override
  String get keyCopied => 'गेटवे कुंजी कॉपी हुई';

  @override
  String get copyKey => 'क्लाइंट कुंजी कॉपी करें';

  @override
  String get networkSettings => 'नेटवर्क सेटिंग';

  @override
  String get browserOrigins => 'अनुमत ब्राउज़र ऑरिजिन (हर पंक्ति में एक)';

  @override
  String get localPeer => 'स्थानीय पीयर आईडी';

  @override
  String get copyPeer => 'पीयर आईडी कॉपी करें';

  @override
  String get peerCopied => 'पीयर आईडी कॉपी हुई';

  @override
  String get listenAddress => 'लिसन पता';

  @override
  String get disabled => 'बंद';

  @override
  String get trustedPeers => 'विश्वसनीय पीयर';

  @override
  String get clients => 'क्लाइंट कनेक्शन';

  @override
  String get clientPicker => 'क्लाइंट';

  @override
  String get clientAddressPending =>
      'इस क्लाइंट का पता पाने के लिए गेटवे शुरू करें।';

  @override
  String get clientSettings => 'क्लाइंट सेटिंग';

  @override
  String get clientResources => 'स्थानीय संसाधन';

  @override
  String get supportedClients => 'क्लाइंट प्रोफ़ाइल';

  @override
  String get noProviderModels => 'कोई मॉडल कॉन्फ़िगर नहीं है';

  @override
  String get noMatchingAttempts => 'आपकी खोज से कोई अनुरोध मेल नहीं खाता।';

  @override
  String get routeRequests => 'दर्ज अनुरोध';

  @override
  String get routeInProgress => 'जारी';

  @override
  String get routeAdditionalAttempts => 'अतिरिक्त प्रयास';

  @override
  String get routeFailedRequests => 'विफल अनुरोध';

  @override
  String get agentRoot => 'एजेंट API का रूट URL';

  @override
  String get copyRoot => 'रूट URL कॉपी करें';

  @override
  String get rootCopied => 'रूट URL कॉपी हुआ';

  @override
  String get agentHelp =>
      'Chat Completions और Responses क्लाइंट के लिए /v1 जोड़ें। रूट इतिहास में चुना हुआ एजेंट दिखेगा।';

  @override
  String get tunnel => 'दूरस्थ गेटवे टनल';

  @override
  String get disconnected => 'कनेक्शन बंद';

  @override
  String get connect => 'कनेक्ट करें';

  @override
  String get disconnect => 'कनेक्शन काटें';

  @override
  String get apiBase => 'API बेस URL';

  @override
  String get copyBase => 'बेस URL कॉपी करें';

  @override
  String get baseCopied => 'API बेस URL कॉपी हुआ';

  @override
  String get changed => 'प्रदाता सेटिंग बदल गई हैं। मॉडल फिर लोड करें।';

  @override
  String get catalogRefreshInterval => 'मॉडल सूची रीफ़्रेश करने का अंतराल';

  @override
  String get catalogAutoInclude =>
      'इन नियमों से मेल खाने वाले मॉडल अपने आप शामिल करें';

  @override
  String modelsRead(int count) {
    return '$count मॉडल मिले। सहेजने से पहले सूची बदल सकते हैं।';
  }

  @override
  String get presetLoaded =>
      'प्रीसेट मॉडल लोड हो गए। खाते के अनुसार सूची बदलें।';

  @override
  String get editProvider => 'प्रदाता संपादित करें';

  @override
  String get searchPresets => 'नाम से प्रीसेट खोजें';

  @override
  String get providerId => 'प्रदाता आईडी';

  @override
  String get renameProvider => 'प्रदाता का नाम बदलें';

  @override
  String get keyEnv => 'API कुंजी का परिवेश चर';

  @override
  String get keyHint => 'स्थानीय सेवा या AWS IAM वाले Bedrock के लिए वैकल्पिक';

  @override
  String get resourceRoot => 'संसाधन का रूट URL';

  @override
  String get modelIds => 'अपस्ट्रीम मॉडल आईडी, हर पंक्ति में एक';

  @override
  String get providerFallback =>
      'वैकल्पिक मॉडल या समूह, क्रम से हर पंक्ति में एक';

  @override
  String get allowProviderFallback =>
      'अन्य प्रदाताओं के वैकल्पिक अनुरोध स्वीकार करें';

  @override
  String protocolBase(String value) {
    return '$value का बेस URL';
  }

  @override
  String get catalogUrl => 'मॉडल कैटलॉग URL (वैकल्पिक)';

  @override
  String get catalogHint => 'डिफ़ॉल्ट कैटलॉग के लिए खाली छोड़ें';

  @override
  String get readingModels => 'मॉडल लोड हो रहे हैं';

  @override
  String get readModels => 'मॉडल कैटलॉग लोड करें';

  @override
  String get requiredField => 'यह फ़ील्ड आवश्यक है।';

  @override
  String get createGroup => 'रूट समूह बनाएँ';

  @override
  String get editGroup => 'रूट समूह संपादित करें';

  @override
  String get groupId => 'रूट समूह आईडी';

  @override
  String get raisePriority => 'प्राथमिकता बढ़ाएँ';

  @override
  String get removeMember => 'सदस्य हटाएँ';

  @override
  String get addCandidate => 'संभावित मॉडल जोड़ें';

  @override
  String get connectRemote => 'दूरस्थ गेटवे से कनेक्ट करें';

  @override
  String get remoteQuic => 'दूरस्थ QUIC पता (/p2p/PeerID सहित)';

  @override
  String get localTunnel => 'स्थानीय टनल का लिसन पता';

  @override
  String get tunnelHelp =>
      'दूरस्थ गेटवे पर इस पीयर आईडी को अनुमति दें। स्थानीय टनल के क्लाइंट दूरस्थ गेटवे की कुंजी इस्तेमाल करते हैं।';

  @override
  String get loopback => 'HTTP लूपबैक पता';

  @override
  String get peerListen => 'P2P लिसन पता (बंद करने के लिए खाली छोड़ें)';

  @override
  String get allowedPeers => 'अनुमति प्राप्त पीयर आईडी, हर पंक्ति में एक';

  @override
  String get rotateMembers => 'पहले सदस्य को बारी-बारी से चुनें';
}
