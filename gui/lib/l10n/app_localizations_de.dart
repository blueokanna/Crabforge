// ignore: unused_import
import 'package:intl/intl.dart' as intl;

import 'app_localizations.dart';

// ignore_for_file: type=lint

/// The translations for German (`de`).
class AppLocalizationsDe extends AppLocalizations {
  AppLocalizationsDe([String locale = 'de']) : super(locale);

  @override
  String get subscriptionUsage => 'Abonnementnutzung';

  @override
  String get registerSubscriptionPlugin => 'Abo-Plugin registrieren';

  @override
  String get connectCopilot => 'GitHub Copilot verbinden';

  @override
  String get copilotAdapterFile => 'Crabforge-Adapter für Copilot auswählen';

  @override
  String get copilotRuntimeFile =>
      'Ausführbare Datei der offiziellen Copilot-Laufzeit auswählen';

  @override
  String get subscriptionPluginTrust =>
      'Registriere nur lokale Programme, denen du vertraust.';

  @override
  String get subscriptionPluginBrowser =>
      'Schließe die Anmeldung im Browser ab.';

  @override
  String get subscriptionQuotaUnknown => 'Verbleibendes Kontingent unbekannt';

  @override
  String get subscriptionAccountUnavailable => 'Kontostatus nicht verfügbar';

  @override
  String get providerAdvanced => 'Erweiterte Einstellungen';

  @override
  String get providerProtocol => 'API-Protokoll';

  @override
  String get providerApiKey => 'API-Schlüssel (optional)';

  @override
  String get invalidProviderApiKey =>
      'Gib bis zu 4096 druckbare ASCII-Zeichen ohne Leerzeichen ein.';

  @override
  String get customProvider => 'Eigener Anbieter';

  @override
  String get providerApiKeyHelp =>
      'Wird im lokalen Datenordner von Crabforge gespeichert. Leer lassen, um den aktuellen Schlüssel zu behalten.';

  @override
  String get quickClientSetup => 'Schnelleinrichtung';

  @override
  String get quickClientSetupHelp =>
      'Wähle einen erkannten Client aus, um einen empfohlenen Anbieter anzuzeigen und den Client mit diesem Gateway zu verbinden.';

  @override
  String get clientCliReady => 'CLI gefunden';

  @override
  String get clientAppReady => 'Desktop-App gefunden';

  @override
  String get clientProfileFound => 'Lokales Profil gefunden';

  @override
  String get clientNotDetected => 'CLI nicht gefunden';

  @override
  String get clientInstallGuide => 'Installationsanleitung';

  @override
  String configureProvider(String name) {
    return '$name einrichten';
  }

  @override
  String get copyLaunchCommand => 'Startbefehl kopieren';

  @override
  String get clientLaunchHelp =>
      'Starte das Gateway und führe den kopierten Befehl im Projektordner aus.';

  @override
  String get clientFixedPort =>
      'Lege unter Gateway einen festen Port fest, um Clients einzurichten oder Startbefehle zu kopieren.';

  @override
  String get configureClient => 'Client-Konfiguration schreiben';

  @override
  String get configureClientHelp =>
      'Füge der Client-Konfiguration die Gateway-Adresse und den Modellkatalog hinzu. Verwende den Standardpfad oder wähle eine vorhandene Datei.';

  @override
  String get chooseClientConfig => 'Datei auswählen';

  @override
  String get openCodeConfigured =>
      'Führe in OpenCode /reload aus. Gib mit /connect den Gateway-Schlüssel ein und wähle mit /models ein Crabforge-Modell.';

  @override
  String get harnessConfigured =>
      'Setze den Gateway-Schlüssel für settings.yaml in CRABFORGE_API_KEY oder für einen Cordis-Patch in CRABFORGE_GATEWAY_KEY. Öffne DeepSeek Harness erneut.';

  @override
  String get shellClientConfigured =>
      'Führe den kopierten Befehl im Terminal aus, um diese Konfiguration mit dem Gateway-Schlüssel zu öffnen.';

  @override
  String get clientCommandCopied => 'Startbefehl kopiert';

  @override
  String get clientConnectionSettings => 'Verbindungseinstellungen';

  @override
  String get harnessSetupHelp =>
      'Öffne in DeepSeek Harness Einstellungen → Modelle und füge einen eigenen Anbieter hinzu. Verwende die Anbieter-ID, Basis-URL, das Protokoll und die Modell-ID unten. Füge den Crabforge-Clientschlüssel ein.';

  @override
  String get workBuddySetupHelp =>
      'Wähle in WorkBuddy Einstellungen → Modelle → Modell hinzufügen → Benutzerdefiniert. Aktiviere das benutzerdefinierte Protokoll in den erweiterten Einstellungen. Gib Endpunkt, genaue Modell-ID und Crabforge-Clientschlüssel ein. Aktiviere für Agentenaufgaben die Werkzeugaufrufe.';

  @override
  String get harnessGatewayHelp =>
      'Starte das Gateway, um den Clientschlüssel zu kopieren.';

  @override
  String get accountUsage => 'Konten und Guthaben';

  @override
  String get agyUsageHelp =>
      'Nach der Anmeldung in der Antigravity CLI zeigt /usage die Modellkontingente und Rücksetzzeiten an. Mit /credits siehst du dein KI-Guthaben.';

  @override
  String get agyOpenCli => 'Antigravity CLI öffnen';

  @override
  String get agyManualSignIn => 'Mit Autorisierungscode anmelden';

  @override
  String get agyAuthorizationHelp =>
      'Wenn die CLI keinen Browser öffnen kann, rufen Sie die angezeigte Google-Adresse im Browser auf und geben Sie den Autorisierungscode in der CLI ein. Google bestimmt, welche Konten und Regionen unterstützt werden.';

  @override
  String get agySignInRequired =>
      'Öffne die Antigravity CLI und melde dich an. Aktualisiere dann hier die Nutzung.';

  @override
  String get agyLaunchFailed =>
      'Antigravity CLI konnte nicht geöffnet werden. Prüfe dein Terminal und die Antigravity-Einstellungen.';

  @override
  String get agySharedGateway =>
      'Antigravity CLI nutzt das Gateway der Desktop-App. Für dein Google-Konto deaktiviere dieses Gateway oder wende dich an deine Administration. Ein Crabforge-Modell kannst du weiterhin direkt starten.';

  @override
  String get usageRefresh => 'Verbrauch aktualisieren';

  @override
  String get usageApiBlocked =>
      'Laut Anbieter reicht das Guthaben für API-Anfragen nicht aus.';

  @override
  String get usageApiBalance => 'API-Guthaben';

  @override
  String get extensions => 'Erweiterungen';

  @override
  String get privacyGuard => 'Datenschutz-Hook in Rust';

  @override
  String get privacyGuardHelp =>
      'Blockiert erkannte Zugangsdaten und E-Mail-Adressen in Eingaben. crabforge-cli muss im PATH des Clients liegen.';

  @override
  String get requestRedaction => 'Ausgehende Anfragen maskieren';

  @override
  String get requestRedactionHelp =>
      'Maskiert gängige API-Schlüssel, Bearer-Token, private Schlüssel und E-Mail-Adressen in JSON vor der Weiterleitung. Multipart-Uploads sind dabei deaktiviert.';

  @override
  String get requestRedactionRunning =>
      'Stoppe das Gateway, um die Maskierung zu ändern.';

  @override
  String get noSubscriptionUsage =>
      'Für diesen Schlüssel wurden keine Nutzungszeiträume gemeldet.';

  @override
  String quotaUsed(String amount) {
    return '$amount verbraucht';
  }

  @override
  String quotaBalance(String amount) {
    return 'Verbleibendes Guthaben: $amount';
  }

  @override
  String quotaReset(String time) {
    return 'Zurücksetzung am $time';
  }

  @override
  String get quotaSeparate =>
      'Separates Kontingent oder Abrechnung bei Überschreitung';

  @override
  String quotaWindow(String kind) {
    String _temp0 = intl.Intl.selectLogic(kind, {
      'allowance': 'Kontingent',
      'month': 'Monat',
      'session': 'Sitzungslimit',
      'extra': 'Zusätzliche Nutzung',
      'monthly': 'Monatliches Guthaben',
      'purchased': 'Gekauftes Guthaben',
      'free': 'Kostenloses Guthaben',
      'credits': 'Credits',
      'videos': 'Videos',
      'other': 'Kontingent',
    });
    return '$_temp0';
  }

  @override
  String quotaDuration(String unit, String amount) {
    String _temp0 = intl.Intl.selectLogic(unit, {
      'days': '$amount T.',
      'hours': '$amount Std.',
      'other': '$amount Min.',
    });
    return '$_temp0';
  }

  @override
  String get memorySync => 'Gedächtnis synchronisieren';

  @override
  String get backupBucket => 'S3-Bucket und Ordner';

  @override
  String get backupAzureContainer => 'Azure-Konto, Container und Ordner';

  @override
  String get backupAzureEndpoint => 'Blob-Endpunkt-URL (optional)';

  @override
  String get backupAzureCredential =>
      'Container-SAS-URL, SAS-Token oder Kontoschlüssel';

  @override
  String get backupEndpoint => 'Endpunkt-URL (bei AWS optional)';

  @override
  String get backupRegion => 'Signaturregion (optional)';

  @override
  String get backupPathStyle => 'Bucket-Namen im URL-Pfad verwenden';

  @override
  String get backupAccessKey => 'Zugriffsschlüssel-ID';

  @override
  String get backupSecretKey => 'Geheimer Zugriffsschlüssel';

  @override
  String get backupRepository => 'Privates GitHub-Repository und Ordner';

  @override
  String get backupBranch => 'Branch (optional)';

  @override
  String get backupToken => 'Token mit Lese- und Schreibzugriff auf Inhalte';

  @override
  String get memorySyncUrl => 'WebDAV-Ordner oder Sicherungs-URL';

  @override
  String get memorySyncUser => 'WebDAV-Benutzername (optional)';

  @override
  String get memorySyncPassword => 'WebDAV-Kennwort';

  @override
  String get memorySyncPassphrase => 'Passphrase der Sicherung';

  @override
  String get memorySyncPreview => 'Vorschau';

  @override
  String get memorySyncApply => 'Synchronisieren';

  @override
  String get memorySyncComplete => 'Synchronisierung abgeschlossen';

  @override
  String get syncSaved => 'Gespeichertes Ziel';

  @override
  String get syncSave => 'Dieses Ziel speichern';

  @override
  String get syncReplace => 'Gespeichertes Ziel ersetzen';

  @override
  String get syncSaveHelp =>
      'Beim Anwenden werden die Zugangsdaten auf diesem Gerät gespeichert. Die automatische Synchronisierung läuft bei aktivem Gateway.';

  @override
  String get syncInterval => 'Synchronisierungsintervall';

  @override
  String get syncManual => 'Nur manuell';

  @override
  String get syncNow => 'Jetzt synchronisieren';

  @override
  String get syncForget => 'Ziel entfernen';

  @override
  String get syncFailed => 'Die letzte Synchronisierung ist fehlgeschlagen.';

  @override
  String get syncLast => 'Letzte erfolgreiche Synchronisierung';

  @override
  String get syncNext => 'Nächster Versuch';

  @override
  String get syncRetryAfter => 'Erneuter Versuch möglich ab';

  @override
  String get syncUnavailable =>
      'Die gespeicherten Zugangsdaten konnten nicht gelesen werden. Sie können einmalig synchronisieren oder das Ziel entfernen und erneut speichern.';

  @override
  String memorySyncChanges(
    String downloaded,
    String updated,
    String removed,
    String uploaded,
  ) {
    return 'Herunterladen $downloaded · Aktualisieren $updated · Entfernen $removed · Hochladen $uploaded';
  }

  @override
  String get memoryTidy => 'Nächtliche Gedächtnispflege';

  @override
  String get memoryTidyHelp =>
      'Wenn aktiviert, beginnt die Pflege nach 3 Uhr Ortszeit. Das Gateway sendet die gespeicherten Erinnerungen an die gewählte Modellroute, um doppelte und veraltete Einträge zu finden. Selbst verfasste und angeheftete Einträge sind geschützt.';

  @override
  String get memoryTidyRun => 'Jetzt aufräumen';

  @override
  String get memoryTidyUndo => 'Letzte Bereinigung rückgängig machen';

  @override
  String memoryTidyChanged(String count) {
    return 'Geänderte Erinnerungen ($count)';
  }

  @override
  String memoryTidyRestored(String count) {
    return 'Rückgängig gemachte Änderungen ($count)';
  }

  @override
  String get interfaceFont => 'Schriftart';

  @override
  String get importSlashCommands => 'Slash-Befehle importieren';

  @override
  String get commandImportSource =>
      'Markdown- oder TOML-Datei, lokaler Ordner oder Git-URL';

  @override
  String get commandChooseFile => 'Befehlsdatei auswählen';

  @override
  String get projectHookAssignment => 'Hook-Zuweisung im Projekt bearbeiten';

  @override
  String get sharedSubagents => 'Freigegebene Subagenten';

  @override
  String get importSubagents => 'Subagenten importieren';

  @override
  String get subagentImportSource =>
      'Markdown-Datei, lokaler Ordner oder Git-URL';

  @override
  String get subagentChooseFile => 'Markdown-Datei auswählen';

  @override
  String get subagentChooseFolder => 'Quellordner auswählen';

  @override
  String get subagentScanSource => 'Quelle durchsuchen';

  @override
  String get subagentImportTruncated =>
      'Nur ein Teil der Quelle wurde durchsucht. Wählen Sie einen kleineren Ordner, um weitere Dateien zu sehen.';

  @override
  String subagentImportStatus(String status) {
    String _temp0 = intl.Intl.selectLogic(status, {
      'update': 'Aktualisierung verfügbar',
      'unchanged': 'Bereits importiert',
      'edited': 'Lokale Änderungen beibehalten',
      'other': '',
    });
    return '$_temp0';
  }

  @override
  String get findNativeResources => 'Vorhandene Dateien suchen';

  @override
  String get noNativeResources => 'Keine vorhandenen Dateien gefunden';

  @override
  String get nativeResourceScanLimit =>
      'Die ersten 512 gefundenen Dateien werden angezeigt.';

  @override
  String get adoptResourceDetails =>
      'Crabforge verwaltet diese Datei an ihrem aktuellen Speicherort. Wird die Client-Zuweisung aufgehoben, kann die unveränderte Datei entfernt werden.';

  @override
  String get agentSubagents => 'Subagenten';

  @override
  String get agentCommands => 'Schrägstrichbefehle';

  @override
  String get addSubagent => 'Subagent hinzufügen';

  @override
  String get addSlashCommand => 'Schrägstrichbefehl hinzufügen';

  @override
  String get resourceUserScope => 'Benutzerprofile';

  @override
  String get noAgentResources => 'Keine Einträge gespeichert';

  @override
  String get resourcePlacements => 'Veröffentlichungsdetails';

  @override
  String get agentResourceName => 'Name';

  @override
  String get agentResourceDescription => 'Beschreibung';

  @override
  String get agentResourcePrompt => 'Prompt';

  @override
  String get resourceSkillNames => 'Skill-Namen, einer pro Zeile';

  @override
  String get resourceMcpNames => 'MCP-Servernamen, einer pro Zeile';

  @override
  String get commandArgumentHelp =>
      'Verwende \$ARGUMENTS für alle Argumente und \$1, \$2 usw. für einzelne Argumente in kompatiblen Clients.';

  @override
  String get agentHooks => 'Hooks';

  @override
  String get syncHooks => 'Hook-Definitionen synchronisieren';

  @override
  String get syncHooksHelp =>
      'Befehle, Ereignisse, Filter und Zeitlimits synchronisieren. Client- und Projektzuweisungen bleiben auf diesem Gerät. Prüfen Sie jeden heruntergeladenen Befehl vor der Zuweisung.';

  @override
  String get addHook => 'Hook hinzufügen';

  @override
  String get editHook => 'Hook bearbeiten';

  @override
  String get adoptHook => 'Hook übernehmen';

  @override
  String get noHooks => 'Keine Hooks gespeichert';

  @override
  String get installedHooks => 'Hooks in den Client-Einstellungen';

  @override
  String get removeInstalledHook => 'Installierten Hook entfernen';

  @override
  String get hookBackups => 'Hook-Sicherungen';

  @override
  String get restoreHookBackup => 'Hook-Sicherung wiederherstellen';

  @override
  String get hookBackupRestored => 'Wiederhergestellt';

  @override
  String get hookBackupChanged => 'Client-Einstellungen wurden geändert';

  @override
  String get hookBackupUnavailable =>
      'Ursprüngliches Profil oder Datei nicht verfügbar';

  @override
  String get hookName => 'Name des Hooks';

  @override
  String get hookDescription => 'Beschreibung (optional)';

  @override
  String get hookEvent => 'Ereignis';

  @override
  String get hookMatcher => 'Filter';

  @override
  String get hookAllTools => 'Alle Werkzeuge';

  @override
  String get hookShellTool => 'Shell-Befehle';

  @override
  String get hookEditTool => 'Dateibearbeitungen';

  @override
  String get hookCommand => 'Vom Client ausgeführter Befehl';

  @override
  String get hookTimeout => 'Zeitlimit in Sekunden (optional)';

  @override
  String get hookTurnEnd => 'Ende des Gesprächsschritts';

  @override
  String get hookAfterTool => 'Nach dem Werkzeugaufruf';

  @override
  String get hookBeforeTool => 'Vor dem Werkzeugaufruf';

  @override
  String get hookPrompt => 'Nach Absenden der Eingabe';

  @override
  String get hookSessionStart => 'Sitzungsbeginn';

  @override
  String get hookExisting => 'Passender Hook bereits vorhanden';

  @override
  String get hookConflict => 'Vorhandene Hooks beibehalten';

  @override
  String get agentEnvironment => 'Umgebungsvariablen';

  @override
  String get syncEnvironment => 'Variablennamen synchronisieren';

  @override
  String get syncEnvironmentHelp =>
      'Nur Namen werden geteilt. Werte und Clientzuweisungen bleiben auf diesem Gerät. Geben Sie vor der Zuweisung einer heruntergeladenen Variable lokal einen Wert ein.';

  @override
  String get noEnvironmentVariables => 'Keine Variablen gespeichert';

  @override
  String get addVariable => 'Variable hinzufügen';

  @override
  String get editVariable => 'Variable bearbeiten';

  @override
  String get variableName => 'Variablenname';

  @override
  String get variableValue => 'Wert';

  @override
  String get showVariableValue => 'Wert anzeigen';

  @override
  String get hideVariableValue => 'Wert ausblenden';

  @override
  String get nativeVariableExists => 'Bereits gesetzt';

  @override
  String get nativeVariableConflict => 'Vorhandener Wert beibehalten';

  @override
  String get memoryLibrary => 'Gedächtnis';

  @override
  String get agentRules => 'Regeln';

  @override
  String get agentSkills => 'Skills';

  @override
  String get skillGroups => 'Skill-Gruppen';

  @override
  String get editSkillGroup => 'Skill-Gruppe bearbeiten';

  @override
  String get skillGroupHelp =>
      'Ausgewählte Skills wechseln aus ihrer bisherigen Gruppe in diese Gruppe. Clientzuweisungen bleiben erhalten.';

  @override
  String get ungroupSkills => 'Gruppe auflösen';

  @override
  String get ungroupedSkills => 'Ohne Gruppe';

  @override
  String get noMatchingSkills => 'Keine passenden Skills';

  @override
  String get skillGroupsSkipped =>
      'Gruppenänderungen wurden übersprungen. Prüfen Sie die Verfügbarkeit aller Skills sowie neue oder inkompatible Gruppen.';

  @override
  String get importSkill => 'Skill importieren';

  @override
  String get applySkills => 'Skills anwenden';

  @override
  String get noSkills => 'Keine Skills importiert';

  @override
  String get editSkill => 'Skill-Zuweisungen bearbeiten';

  @override
  String get skillSourceFolder => 'Lokaler Ordner oder Git-URL';

  @override
  String get checkSkillUpdate => 'Nach Updates suchen';

  @override
  String get browseRepositorySkills => 'Skills in der Quelle durchsuchen';

  @override
  String get noRepositorySkills =>
      'In dieser Quelle sind keine weiteren Skills verfügbar.';

  @override
  String get dismissSkillCandidate => 'Skill ausblenden';

  @override
  String get skillUpToDate => 'Die Skill-Dateien sind aktuell.';

  @override
  String get skillUpdateAvailable =>
      'Neue Skill-Dateien sind verfügbar. Importieren Sie die Dateien erneut.';

  @override
  String get skillRemovedUpstream =>
      'Der ausgewählte Ordner enthält keine SKILL.md mehr.';

  @override
  String get installedSkills => 'Installierte Skills';

  @override
  String get adoptSkill => 'In Crabforge verwalten';

  @override
  String get adoptSkillHint =>
      'Crabforge speichert eine Kopie der Dateien und verwaltet diesen Ordner. Beim Aufheben der Zuweisung kann der unveränderte Ordner entfernt werden.';

  @override
  String get mcpLibrary => 'MCP-Bibliothek';

  @override
  String get mcpOAuthClient => 'Öffentliche OAuth-Client-ID (optional)';

  @override
  String get mcpAccountLabel => 'Kontoname';

  @override
  String get mcpAddAccount => 'Konto hinzufügen';

  @override
  String get mcpExpired => 'Erneut anmelden, um den Zugriff wiederherzustellen';

  @override
  String get mcpOAuthHelp =>
      'Melde dich im Browser an. Während der Anmeldung kann nur der Gateway-Inhaber auf diesem Gerät den Server verwenden. Lass die ID für die automatische Registrierung leer.';

  @override
  String get assignMcpServer => 'Diesem Projekt zuweisen';

  @override
  String get unassignMcpServer => 'Projektzuweisung aufheben';

  @override
  String get syncMcpLibrary => 'Zuweisungen synchronisieren';

  @override
  String get syncMcpDefinitions => 'Serverdefinitionen synchronisieren';

  @override
  String get syncCommands => 'Slash-Befehle synchronisieren';

  @override
  String get syncSubagents => 'Unteragenten synchronisieren';

  @override
  String get syncResourcesHelp =>
      'Definitionen der Benutzerbibliothek synchronisieren. Prüfen Sie die heruntergeladenen Prompts vor der Zuweisung zu einem Client oder Projekt. Die Vorschau zeigt die Größe und einen kurzen Fingerabdruck.';

  @override
  String get syncResourcesSkipped =>
      'Verwendete, vertrauliche, inkompatible oder ungeprüfte Definitionen wurden übersprungen';

  @override
  String get syncMcpDefinitionsHelp =>
      'Prüfe die Serverdefinitionen in der verschlüsselten Sicherung. Heruntergeladene Server sind zunächst deaktiviert. Anmeldungen und Projektzuweisungen bleiben auf diesem Gerät. Verweise für Zugangsdaten auf Umgebungsvariablen.';

  @override
  String get syncMcpDefinitionsSkipped =>
      'Zum Schutz lokaler Einstellungen oder Zugangsdaten übersprungene Server';

  @override
  String get refreshSkill => 'Dateien neu importieren';

  @override
  String get projectMcp => 'Projekt-MCP';

  @override
  String get addMcpServer => 'MCP-Server hinzufügen';

  @override
  String get editMcpServer => 'MCP-Server bearbeiten';

  @override
  String get noMcpServers => 'Keine MCP-Server konfiguriert';

  @override
  String get mcpServerName => 'Servername';

  @override
  String get mcpShared => 'MCP-Router verwenden, wenn er aktiviert ist';

  @override
  String get mcpOnDemand =>
      'Bei mehr als 10 Werkzeugen für Clients ohne Werkzeugsuche nur bei Bedarf laden';

  @override
  String get mcpSessionAgents =>
      'Lokale MCP-Clients dürfen Gespräche und Werkzeugausgaben dieser Agenten durchsuchen und lesen';

  @override
  String get mcpKeepAlive => 'Server bei Inaktivität weiterlaufen lassen';

  @override
  String get mcpIdle => 'Leerlaufzeit in Sekunden';

  @override
  String get mcpDisabledTools =>
      'Deaktivierte Werkzeuge, durch Kommas getrennt';

  @override
  String get addRule => 'Regel hinzufügen';

  @override
  String get editRule => 'Regel bearbeiten';

  @override
  String get syncRules => 'Regeln anwenden';

  @override
  String get syncRuleDefinitions => 'Regeln synchronisieren';

  @override
  String get syncSkills => 'Skills synchronisieren';

  @override
  String get syncPlugins => 'Plugin-Pakete synchronisieren';

  @override
  String get syncPluginsHelp =>
      'Vollständige Plugin-Ordner in der verschlüsselten Sicherung zusammenführen. Prüfen Sie heruntergeladene Dateien vor der Projektzuweisung. Quellen, Installationen und Projektzuweisungen bleiben auf diesem Gerät.';

  @override
  String get syncSkillsHelp =>
      'Gruppen, SKILL.md und zugehörige Dateien einschließlich Skripten synchronisieren. Quellpfade und Clientzuweisungen bleiben auf diesem Gerät. Prüfen Sie die heruntergeladenen Dateien, bevor Sie einen Skill zuweisen.';

  @override
  String get syncRuleDefinitionsHelp =>
      'Markdown und Dateimuster synchronisieren. Heruntergeladene Regeln sind zunächst nicht zugewiesen. Prüfen Sie Text und Geltungsbereich vor der Clientauswahl. Regeln ohne Dateimuster gelten für alle Gespräche.';

  @override
  String get noRules => 'Keine Regeln gespeichert';

  @override
  String get ruleName => 'Regelname';

  @override
  String get ruleBody => 'Markdown-Anweisungen';

  @override
  String get rulePaths => 'Pfadmuster (optional, eines pro Zeile)';

  @override
  String get ruleRequired => 'Dies ist ein Pflichtfeld.';

  @override
  String ruleStatus(String value) {
    String _temp0 = intl.Intl.selectLogic(value, {
      'applied': 'Angewendet',
      'pending': 'Ausstehend',
      'removed': 'Entfernt',
      'conflict': 'Vorhandene Datei beibehalten',
      'other': 'Anwendung fehlgeschlagen',
    });
    return '$_temp0';
  }

  @override
  String get agentSessions => 'Lokale Sitzungen';

  @override
  String get allAgents => 'Alle Agenten';

  @override
  String get noAgentSessions => 'Keine lokalen Sitzungen gefunden';

  @override
  String unreadableSessions(int count) {
    return 'Nicht lesbare Sitzungsdateien ($count)';
  }

  @override
  String get copySessionId => 'Sitzungs-ID kopieren';

  @override
  String get sessionWorkingFolder => 'Arbeitsordner';

  @override
  String get sessionProfileFolder => 'Profilordner';

  @override
  String get distillTitle => 'Erinnerungen ableiten';

  @override
  String get distillPreview =>
      'Prüfe die Benutzernachrichten unten, bevor du sie an die gewählte Modellroute sendest. Neue Erinnerungen werden zur Prüfung gespeichert.';

  @override
  String get distillSend => 'An Modell senden';

  @override
  String get distillEmpty =>
      'Es wurden keine neuen Erinnerungsvorschläge gefunden.';

  @override
  String get memorySourceQuote => 'Zitat aus der Sitzung';

  @override
  String get agentInstructions => 'Benutzeranweisungen';

  @override
  String get instructionSets => 'Anweisungssätze';

  @override
  String get linkInstructions => 'Markdown-Datei verknüpfen';

  @override
  String get linkedInstructionsHelp =>
      'Beim Veröffentlichen wird der aktuelle Inhalt gelesen. Verknüpfte Sätze bleiben auf diesem Gerät. Bearbeiten Sie den Text in der Originaldatei.';

  @override
  String get followInstructions =>
      'Diesen Client bei Änderungen verknüpfter Dateien aktualisieren';

  @override
  String get stopFollowingInstructions =>
      'Automatische Dateiaktualisierungen beenden';

  @override
  String get instructionSetIdHelp =>
      'Eindeutige ID mit bis zu 128 Zeichen eingeben. Mit A–Z, a–z oder 0–9 beginnen. Auch Punkt, Binde- und Unterstrich sind erlaubt.';

  @override
  String get addInstructionSet => 'Neuer Anweisungssatz';

  @override
  String get editInstructionSet => 'Anweisungssatz bearbeiten';

  @override
  String get instructionSetHelp =>
      'Aktive Sätze werden der Reihe nach für die ausgewählten Clients kombiniert. Prüfen Sie die Vorschau, bevor Sie die verwalteten Anweisungen dieses Clients ersetzen.';

  @override
  String get instructionExtra => 'Ergänzungen für diesen Client';

  @override
  String get publishInstructions => 'Anweisungen veröffentlichen';

  @override
  String get noInstructions =>
      'Für diesen Client sind keine Anweisungen ausgewählt';

  @override
  String get syncInstructions => 'Anweisungssätze synchronisieren';

  @override
  String get syncInstructionsHelp =>
      'Namen und Markdown synchronisieren. Heruntergeladene Sätze sind zunächst deaktiviert. Zuweisungen, Ergänzungen und Veröffentlichung bleiben lokal.';

  @override
  String get moveEarlier => 'Nach oben';

  @override
  String get moveLater => 'Nach unten';

  @override
  String get antigravitySharedInstructions =>
      'Antigravity und agy nutzen diese Datei gemeinsam. Wenn Sie hier Erinnerungen veröffentlichen, können beide Clients globale und agy-spezifische Notizen lesen.';

  @override
  String get agentMemoryDigest => 'Benutzergedächtnis';

  @override
  String get agentMemoryDigestHelp =>
      'Beim Veröffentlichen werden Einträge aus dem globalen Gedächtnis und dem Gedächtnis dieses Agenten in seine Benutzeranweisungen geschrieben.';

  @override
  String get autoPublishAgentMemory => 'Gedächtnis täglich veröffentlichen';

  @override
  String get autoPublishAgentMemoryHelp =>
      'Solange das Gateway läuft, wird die Zusammenfassung der aktiven Einträge in dieser Datei täglich aktualisiert.';

  @override
  String get agentMemoryDigestEmpty =>
      'Es gibt keine aktiven globalen oder agentenspezifischen Einträge zum Veröffentlichen.';

  @override
  String get projectMemory => 'Projektgedächtnis';

  @override
  String get publishMemory => 'Zusammenfassung veröffentlichen';

  @override
  String get projectMemoryHelp =>
      'Die Zusammenfassung wird in die Projektanweisungen geschrieben. Alle mit Zugriff auf die Datei können sie lesen.';

  @override
  String get projectMemoryEmpty =>
      'Dieses Projekt hat keine aktiven Erinnerungen zum Veröffentlichen.';

  @override
  String get searchMemories => 'Gedächtnis durchsuchen';

  @override
  String get unreadableMemories => 'Nicht lesbare Gedächtnisdateien';

  @override
  String get noMemoriesFound => 'Keine passenden Einträge';

  @override
  String get addMemory => 'Eintrag hinzufügen';

  @override
  String get editMemory => 'Eintrag bearbeiten';

  @override
  String get memoryScope => 'Geltungsbereich';

  @override
  String get memoryTags => 'Schlagwörter, eines pro Zeile';

  @override
  String get memoryWhy => 'Begründung (optional)';

  @override
  String get memoryKindLabel => 'Typ';

  @override
  String get memoryStateLabel => 'Status';

  @override
  String get pinMemory => 'Eintrag anheften';

  @override
  String memoryKind(String value) {
    String _temp0 = intl.Intl.selectLogic(value, {
      'profile': 'Profil',
      'preference': 'Vorliebe',
      'rule': 'Regel',
      'reference': 'Referenz',
      'fact': 'Fakt',
      'procedure': 'Vorgehen',
      'episode': 'Ereignis',
      'other': 'Typ',
    });
    return '$_temp0';
  }

  @override
  String memoryState(String value) {
    String _temp0 = intl.Intl.selectLogic(value, {
      'active': 'Aktiv',
      'candidate': 'Zu prüfen',
      'archived': 'Archiviert',
      'superseded': 'Ersetzt',
      'other': 'Alle Status',
    });
    return '$_temp0';
  }

  @override
  String get projectInstructions => 'Projektanweisungen';

  @override
  String get projectFolder => 'Projektordner';

  @override
  String get openProject => 'Projekt öffnen';

  @override
  String get restoreInstructions => 'Vorherige Version wiederherstellen';

  @override
  String get relayFallback => 'Relay-Adresse bei Verbindungsfehlern (optional)';

  @override
  String get listView => 'Listenansicht';

  @override
  String get gridView => 'Rasteransicht';

  @override
  String get gatewayProtocol => 'Gateway-Protokoll';

  @override
  String get nativeModelProtocol =>
      'Natives Protokoll des jeweiligen Modells verwenden';

  @override
  String get roleModels => 'Modelle für Rollen';

  @override
  String get roleModelId => 'Modell-ID';

  @override
  String get resetRole => 'Rolle zurücksetzen';

  @override
  String get syncModelCatalog => 'Modellkatalog synchronisieren';

  @override
  String get thinkingLevels => 'Denkstufen';

  @override
  String get sessionThinking => 'Denkstufe der Sitzung';

  @override
  String get mcpVision => 'MCP-Bilderkennung';

  @override
  String get mcpGeneration => 'Bild- und Videoerstellung über MCP';

  @override
  String get mcpImageModel => 'Modell zur Bilderstellung';

  @override
  String get mcpVideo => 'Videoerstellung zulassen';

  @override
  String get mcpVideoModel => 'Modell zur Videoerstellung';

  @override
  String get mcpWebSearch => 'Websuche und Seitenabruf';

  @override
  String get mcpWebSearchHelp =>
      'Codex kann auch bei deaktiviertem MCP-Router suchen. Aktivieren Sie ihn, um beide Tools über MCP anzubieten.';

  @override
  String get mcpSearchCount => 'Standardanzahl der Suchergebnisse';

  @override
  String get mcpMergeSearch => 'Ergebnisse kombinieren mit…';

  @override
  String get mcpFallbackSearch => 'Ersatzdienst hinzufügen…';

  @override
  String get searchFallbackHelp =>
      'Ersatzdienste werden der Reihe nach abgefragt. Erreicht der Hauptdienst sein Kontingent, Guthaben- oder Anfragelimit und scheitern alle Ersatzdienste, kann das Gateway bis zu zwei weitere autorisierte Anbieter abfragen.';

  @override
  String get searchApiPlan => 'Zusätzliche Such-APIs';

  @override
  String get searchApiFirst => 'Such-APIs zuerst verwenden';

  @override
  String get managedSearch => 'Gateway-Suche in Chats verwenden';

  @override
  String get managedSearchHelp =>
      'Diesen Plan für die Live-Websuche in Chats und Codex nutzen. Festgelegte Konten sowie Cache- und Indexsuchen behalten ihre ursprüngliche Route.';

  @override
  String get codexWebRunKeep => 'Profileinstellung beibehalten';

  @override
  String get codexWebRunLive => 'Live-Suche';

  @override
  String get codexWebRunCached => 'Nur Cache';

  @override
  String get codexWebRunHelp =>
      'Bei neuen Profilen ist die Suche deaktiviert. Die Live-Suche läuft über das Gateway. Die Cache-Suche erfordert ein kompatibles Relay.';

  @override
  String get searchApiOrderHelp =>
      'Schlägt die erste Option fehl, sendet das Gateway die Anfrage an die andere. Eine abgeschlossene Suche ohne Treffer beendet die Anfrage.';

  @override
  String get mcpOptionalKey => 'optional';

  @override
  String get mcpKeySelection => 'Auswahl der API-Schlüssel';

  @override
  String get mcpRotateKeys => 'Schlüssel abwechseln';

  @override
  String get mcpOrderedKeys => 'Schlüssel der Reihe nach verwenden';

  @override
  String get thinkingAuto => 'Automatisch';

  @override
  String get thinkingMinimal => 'Minimal';

  @override
  String get thinkingLow => 'Niedrig';

  @override
  String get thinkingMedium => 'Mittel';

  @override
  String get thinkingHigh => 'Hoch';

  @override
  String get thinkingExtraHigh => 'Sehr hoch';

  @override
  String get thinkingMax => 'Maximal';

  @override
  String get ompProfile => 'Oh My Pi-Profil';

  @override
  String get advisorSettings => 'Beratereinstellungen';

  @override
  String get advisorReview => 'Zeitpunkt der Prüfung';

  @override
  String get advisorWait => 'Ausstehende Prüfungen bis zur Pause';

  @override
  String get advisorWake => 'Mindestschweregrad zum Fortsetzen';

  @override
  String get inheritSetting => 'Profilstandard verwenden';

  @override
  String get everyTurn => 'Nach jeder Runde';

  @override
  String get runEnd => 'Am Ende des Laufs';

  @override
  String get allReviews => 'Alle Prüfungen abwarten';

  @override
  String get minorNote => 'Kleinigkeit';

  @override
  String get concernNote => 'Bedenken';

  @override
  String get blockerNote => 'Blockierendes Problem';

  @override
  String get memberPatterns => 'Modellmuster, eines pro Zeile';

  @override
  String get automaticDistillation => 'Erinnerungen automatisch ableiten';

  @override
  String get automaticDistillationHelp =>
      'Bei laufendem Gateway sendet Crabforge Benutzernachrichten aus inaktiven Sitzungen an die gewählte Modellroute. Die Vorschläge lassen sich in der Erinnerungsbibliothek prüfen.';

  @override
  String get distillationEnabled => 'Aktiviert';

  @override
  String get distillationLookback => 'Rückblick in Tagen';

  @override
  String get allSessions => 'Alle aufgelisteten Sitzungen';

  @override
  String get distillationRun => 'Jetzt lesen';

  @override
  String distillationStarted(String date, String time) {
    return 'Letzter Start am $date um $time';
  }

  @override
  String distillationSummary(String attempted, String read, String proposed) {
    return 'Versuche $attempted · Gelesene Sitzungen $read · Neue Vorschläge $proposed';
  }

  @override
  String get reviewMemoryCandidates => 'Vorgeschlagene Erinnerungen prüfen';

  @override
  String get pluginBundles => 'Gemeinsame Plug-in-Bibliothek';

  @override
  String get piProjectPackages => 'Pi-Projektpakete';

  @override
  String get claudeProjectPackages => 'Claude Code-Projektplugins';

  @override
  String get codexProjectPackages => 'Codex-Projektplugins';

  @override
  String get antigravityProjectPackages => 'Antigravity-Projektplugins';

  @override
  String get workspacePluginConfirm =>
      'Der Client kann beim Öffnen dieses vertrauenswürdigen Projekts Code aus dem geprüften Plugin ausführen.';

  @override
  String get claudePackageConfirm =>
      'Claude Code installiert das geprüfte Plugin für dieses Projekt. Beim Öffnen des Projekts kann Claude Code die Hooks des Plugins ausführen.';

  @override
  String get piPackageConfirm =>
      'Pi kann beim Öffnen eines vertrauenswürdigen Projekts Paketerweiterungen ausführen.';

  @override
  String get piExportAssignments => 'Zuweisungen exportieren';

  @override
  String get piApplyAssignments => 'Zuweisungen anwenden';

  @override
  String get piAssignmentsTooLarge =>
      'Die Zuweisungsdatei ist größer als 1 MiB.';

  @override
  String piPackageStatus(String status) {
    String _temp0 = intl.Intl.selectLogic(status, {
      'available': 'Zur Zuweisung verfügbar',
      'applied': 'Zugewiesen',
      'pending': 'Bereit zur Synchronisierung',
      'detached': 'Paket aus der Bibliothek entfernt',
      'conflict': 'Vorhandenen Eintrag beibehalten',
      'other': '',
    });
    return '$_temp0';
  }

  @override
  String get importPluginBundle => 'Plug-in-Paket importieren';

  @override
  String get previewPluginBundle => 'Paketvorschau';

  @override
  String get pluginBundleSource => 'Plug-in-Ordner, Manifest oder Git-URL';

  @override
  String get noPluginBundles => 'Keine Plug-in-Pakete gespeichert.';

  @override
  String get otherPluginEntries => 'Weitere Manifesteinträge';

  @override
  String get noBundleResources => 'Diese Datei enthält keine Ressourcen.';

  @override
  String get copyBundleResource => 'In Bibliothek kopieren';

  @override
  String get bundleResourceCopied => 'In Bibliothek kopiert';

  @override
  String get openPluginArchive => 'TAR-Archiv öffnen';

  @override
  String get exportPluginArchive => 'Plugin-Archiv exportieren';

  @override
  String get pluginArchiveSaved => 'Plugin-Archiv gespeichert';

  @override
  String get pluginCatalog => 'Plug-ins durchsuchen';

  @override
  String get noAvailablePlugins =>
      'Auf diesen Marktplätzen sind keine Plug-ins verfügbar.';

  @override
  String get exportPluginSettings => 'Plug-in-Einstellungen exportieren';

  @override
  String get importPluginSettings => 'Plug-in-Einstellungen importieren';

  @override
  String get claudePlugins => 'Claude Code-Plug-ins';

  @override
  String get pluginMarketplaces => 'Marktplätze';

  @override
  String get addPluginMarketplace => 'Marktplatz hinzufügen';

  @override
  String get pluginSource => 'Marktplatzpfad oder URL';

  @override
  String get installPlugin => 'Plug-in installieren';

  @override
  String get nativePluginRegistry => 'Verzeichnis nativer Plugins';

  @override
  String get nativePluginOpenIndex => 'Registrierungsdatei öffnen';

  @override
  String get nativePluginSearch => 'Plugins suchen';

  @override
  String get nativePluginNoResults => 'Keine passenden Plugins';

  @override
  String get nativePluginUnavailable => 'Kein Programm für diese Plattform';

  @override
  String get nativePluginDigest => 'SHA-256 der veröffentlichten Version';

  @override
  String get nativePluginRuntime => 'Lokale Laufzeit auswählen';

  @override
  String get pluginLocalProfile =>
      'Dem Plugin die Verwendung meiner CLI-Anmeldung erlauben';

  @override
  String get pluginVerifiedBundle =>
      'Ich habe das Release-Paket geprüft. Mitgelieferten SHA-256 verwenden.';

  @override
  String get pluginStandardBilling =>
      'Die Standard-API von Z.ai oder BigModel wird separat abgerechnet. Keinen Coding-Plan-Schlüssel verwenden.';

  @override
  String get pluginFreeModels =>
      'OpenCode CLI · nur kostenlose Zen-Chatmodelle';

  @override
  String get nativePluginTrust =>
      'Dieses Programm läuft mit deinen Benutzerrechten. Prüfe den Herausgeber vor der Installation.';

  @override
  String get updatePlugin => 'Plug-in aktualisieren';

  @override
  String get enablePlugin => 'Plug-in aktivieren';

  @override
  String get disablePlugin => 'Plug-in deaktivieren';

  @override
  String get pluginEnabled => 'Aktiviert';

  @override
  String get noClaudePlugins =>
      'Für diesen Bereich sind keine Claude Code-Plug-ins installiert.';

  @override
  String get shareGroup => 'Gruppe zum Teilen kopieren';

  @override
  String get groupCopied => 'Gruppe in die Zwischenablage kopiert';

  @override
  String get importGroup => 'Gruppe importieren';

  @override
  String get sharedGroupText => 'Text der geteilten Gruppe';

  @override
  String get replaceGroup => 'Vorhandene Gruppe mit derselben ID ersetzen';

  @override
  String get missingMembers => 'Nicht verfügbare Mitglieder';

  @override
  String get replacedMembers => 'Ersetzte Mitglieder';

  @override
  String routeSession(String id) {
    return 'Sitzung $id';
  }

  @override
  String get enableGroup => 'Gruppe aktivieren';

  @override
  String get disableGroup => 'Gruppe deaktivieren';

  @override
  String get listGroupModels =>
      'Modelle der Gruppe in Client-Katalogen anzeigen';

  @override
  String get copyGroup => 'Gruppe duplizieren';

  @override
  String get groupNote => 'Gruppennotiz (optional)';

  @override
  String get firstContentSeconds =>
      'Zeitlimit bis zum ersten Inhalt (Sekunden)';

  @override
  String get groupFirstContentHelp =>
      '0 übernimmt die übergeordnete Einstellung. Bei -1 wird auf das Mitglied gewartet.';

  @override
  String get defaultFirstContentHelp =>
      'Vorgabe für Routinggruppen. Bei 0 oder -1 wird auf jedes Mitglied gewartet.';

  @override
  String get invalidFirstContent =>
      'Geben Sie eine ganze Zahl von -1 bis 2147483647 ein.';

  @override
  String get groupPatienceSeconds => 'Wiederholungszeit (Sekunden)';

  @override
  String get groupPatienceHelp =>
      '0 übernimmt die Vorgabe, -1 deaktiviert Wiederholungen.';

  @override
  String get groupRoutingRules => 'Routingregeln (JSON)';

  @override
  String get invalidGroupRoutingRules =>
      'Geben Sie ein JSON-Regelarray oder ein JSON-Objekt mit einem rules-Array ein.';

  @override
  String get classifyTimeoutSeconds =>
      'Zeitlimit für Klassifizierung (Sekunden)';

  @override
  String get classifyTimeoutHelp =>
      'Geben Sie 1 bis 60 Sekunden ein oder 0 für den Standardwert von 15 Sekunden.';

  @override
  String get defaultGroupPatienceHelp =>
      '0 entspricht 60 Sekunden, -1 deaktiviert Wiederholungen.';

  @override
  String get invalidGroupPatience =>
      'Geben Sie eine ganze Zahl von -1 bis 240 ein.';

  @override
  String get enableMember => 'Mitglied aktivieren';

  @override
  String get disableMember => 'Mitglied deaktivieren';

  @override
  String get manualRouting => 'Manuelle Auswahl';

  @override
  String get selectMember => 'Dieses Mitglied auswählen';

  @override
  String get providerCatalogs => 'models.dev-Katalog-IDs (optional)';

  @override
  String get anthropicAuthHeader => 'Header für den Anthropic-API-Schlüssel';

  @override
  String get deepseekNativeFetch =>
      'DeepSeek Flash darf bei der Websuche Seiten öffnen';

  @override
  String get providerSearches =>
      'Dieser Anbieter unterstützt die Websuche über Messages oder Responses';

  @override
  String get automaticAuthHeader => 'Automatisch';

  @override
  String get autoGroups => 'Gleiche Modelle verschiedener Anbieter gruppieren';

  @override
  String get restoreGroup => 'Gruppe wiederherstellen';

  @override
  String get vertexProject => 'Vertex-AI-Projekteinstellungen';

  @override
  String get cloudProjectId => 'Google-Cloud-Projekt-ID';

  @override
  String get vertexLocation => 'Vertex-AI-Region';

  @override
  String get googleCredentials => 'ADC-Datei (optional)';

  @override
  String get impersonateAccount => 'Zu verwendendes Dienstkonto (optional)';

  @override
  String get models => 'Modelle';

  @override
  String get modelCopied => 'Modell-ID kopiert';

  @override
  String get noModelsFound => 'Keine passenden Modelle';

  @override
  String get routingStrategy => 'Routingstrategie';

  @override
  String get listedOrder => 'Listenreihenfolge';

  @override
  String get weightedOrder => 'Gewichtetes Round-Robin';

  @override
  String get quotaSoonest => 'Früheste Kontingenterneuerung';

  @override
  String get quotaLeastUsed => 'Niedrigster Verbrauch zuerst';

  @override
  String get quotaPace => 'Restliches Wochenkontingent pro Stunde';

  @override
  String get quotaPaceDrain => 'Ablaufende Kontingente pro Konto aufbrauchen';

  @override
  String get routeReceiving => 'Antwort wird empfangen';

  @override
  String get routeFirstToken => 'Erstes Token';

  @override
  String get routeQueued => 'Wartezeit';

  @override
  String get routeTierAsked => 'Angeforderte Dienststufe';

  @override
  String get routeTierSent => 'Gesendete Dienststufe';

  @override
  String get sentModel => 'Übermitteltes Modell';

  @override
  String get listedModelId => 'Modell-ID im Katalog';

  @override
  String get modelApi => 'Anbieter-API';

  @override
  String get modelSpeed => 'Dienststufe';

  @override
  String get inheritTier => 'Dienststufe übernehmen';

  @override
  String get offerFast => 'Clients die Option Fast anbieten';

  @override
  String get offerFastHelp =>
      'Für Anbieter, die Fast unterstützen, aber im Katalog nicht aufführen. Die Standardstufe bleibt erhalten.';

  @override
  String get clientSpeeds => 'Stufe je Client';

  @override
  String get memberSpeeds => 'Stufe je Mitglied';

  @override
  String get tierUnavailable => 'Für diese API nicht verfügbar';

  @override
  String get listedModelIdHelp =>
      'Clients und Routinggruppen verwenden diese ID. Leer lassen, um die ursprüngliche ID des Anbieters zu verwenden.';

  @override
  String get sentModelHelp =>
      '* steht für die Modell-ID im Katalog. Leer lassen, um den Standard zu übernehmen. Gilt für Chat, Responses und Messages einschließlich der Tokenzählung.';

  @override
  String get usageCredits => 'Verbrauchte Credits';

  @override
  String get usageWebSearches => 'Websuchen';

  @override
  String get usagePageReads => 'Seitenabrufe';

  @override
  String get creditRate => 'Credits pro Anfrage';

  @override
  String get routeTierServed => 'Gemeldete Dienststufe';

  @override
  String get routeUpstreamStop => 'Stoppgrund des Anbieters';

  @override
  String get routeCheap => 'Niedrigster festgelegter Preis';

  @override
  String get keyRoutingFollow => 'Gruppenstrategie verwenden';

  @override
  String get quotaDrain => 'Kontingente nacheinander aufbrauchen';

  @override
  String get routeFree => 'Kostenlose Modelle zuerst, dann Listenreihenfolge';

  @override
  String get routeExpiring =>
      'Ablaufendes Freikontingent, dann nächste Erneuerung';

  @override
  String get routeFreeCheap =>
      'Ablaufendes Freikontingent, dann günstigster Preis';

  @override
  String get routeSmall => 'Kleinstes passendes Kontextfenster';

  @override
  String get routeFast => 'Zuletzt schnellste Streams';

  @override
  String get accountFirst => 'An den Anfang der Kontoliste verschieben';

  @override
  String get accountCap => 'Maximale Kontingentnutzung';

  @override
  String get accountExcluded => 'Ausgeschlossene Modell-IDs, eine pro Zeile';

  @override
  String get accountPool => 'Einstellungen für alle Konten dieses Plugins';

  @override
  String get accountAffinity => 'Sitzungsbindung';

  @override
  String get accountPrefer => 'Letztes Konto bevorzugen';

  @override
  String get accountSession => 'Neue Sitzungen verteilen';

  @override
  String get accountStrict => 'Gleiches Konto oder Fehler';

  @override
  String get reportedTokens => 'Gemeldete Tokens';

  @override
  String get modelProfiles => 'Modellprofile für Clients';

  @override
  String get syncProfiles => 'Modellprofile synchronisieren';

  @override
  String get syncProviders => 'Anbieter synchronisieren';

  @override
  String get syncProvidersHelp =>
      'HTTPS-API-Adressen und Modellkataloge synchronisieren. Neue Anbieter sind zunächst deaktiviert. Schlüssel und Anmeldungen bleiben auf diesem Gerät. Änderungen der Adresse und Löschungen auf anderen Geräten werden nicht übernommen.';

  @override
  String get syncProvidersSkipped =>
      'Lokale, inkompatible oder auf einem Gerät entfernte Anbieter wurden übersprungen';

  @override
  String get syncSettings => 'Gateway-Einstellungen synchronisieren';

  @override
  String get syncAgents => 'Aktuelle Modelle synchronisieren';

  @override
  String get syncAgentsHelp =>
      'Modell und unterstützte Denkstufe verbundener Clients synchronisieren. Prüfe die Änderungen vor dem Anwenden. Konten und gespeicherte Modelllisten bleiben getrennt.';

  @override
  String get syncAgentsSkipped =>
      'Clients mit nicht verfügbarer oder privater Auswahl wurden übersprungen';

  @override
  String get syncAgentFiles => 'Client-Einstellungen synchronisieren';

  @override
  String get syncAgentFilesHelp =>
      'Unterstützte Einstellungen aus vorhandenen Konfigurationen von Claude Code, Codex und Pi zusammenführen. Prüfe Änderungen an Berechtigungen und Sandbox vor dem Anwenden. Die geplante Synchronisierung überspringt diese Änderungen. Konten und Modelle bleiben lokal.';

  @override
  String get syncAgentFilesSkipped => 'Übersprungene Dateien und Einstellungen';

  @override
  String get geminiGatewayHelp =>
      'Speichere dieses Modell für agent gemini --saved. Das Gateway verwendet ein separates Gemini-CLI-Profil. Deine Google-Anmeldeeinstellungen bleiben erhalten.';

  @override
  String get agyGatewayHelp =>
      'Speichere dieses Modell für agent agy --saved. Mit agent agy ohne Optionen verwendest du dein Google-Konto. Die Einstellungen der Antigravity CLI bleiben auf diesem Gerät.';

  @override
  String get agySubagent => 'Modell für Unteragenten';

  @override
  String get agyFastTools => 'Stapelverarbeitung im Arbeitsbereich';

  @override
  String get agyFastToolsHelp =>
      'Für vertrauenswürdige Projekte. Antigravity CLI und die Desktop-App können Dateien suchen, lesen und bearbeiten, Shell-Befehle ausführen und neue Sitzungen mit einer Projektübersicht beginnen. Starte Antigravity nach der Änderung neu.';

  @override
  String get agyRequestedModel => 'Das von agy angeforderte Modell verwenden';

  @override
  String get agySubagentHelp =>
      'Leitet Anfragen an integrierte Gemini-Modelle von Unteragenten, Schwarmprozessen und der Hauptsitzung um. Ist das Ziel nicht verfügbar oder fehlt dem Schlüssel die Berechtigung, bleibt es beim angeforderten Modell.';

  @override
  String get syncSettingsHelp =>
      'Zeitlimits für das Routing, Medienmodelle und Sucheinstellungen synchronisieren. Zugangsdaten, Netzwerkzugriff und Datenschutzeinstellungen bleiben auf diesem Gerät.';

  @override
  String get searchFallbacks => 'Alternative Suchanbieter und Modelle';

  @override
  String get modelProfileName => 'Profilname';

  @override
  String get modelProfileHelp =>
      'Wählen Sie je Client eine Liste. Das erste Modell ist, wenn möglich, die Vorgabe. Beim Anwenden werden die Einstellungen der ausgewählten Clients aktualisiert.';

  @override
  String get applyModelProfile => 'Profil anwenden';

  @override
  String get tokenInput => 'Eingabe';

  @override
  String get tokenOutput => 'Ausgabe';

  @override
  String get tokenCache => 'Cache lesen / schreiben';

  @override
  String get tokenRates => 'USD pro Million Tokens';

  @override
  String get modelLimits => 'Modelleinstellungen';

  @override
  String get contextWindow => 'Kontextfenster';

  @override
  String get outputLimit => 'Maximale Ausgabetokens';

  @override
  String get limitHelp =>
      'Tokenanzahl wie 128k oder 1m eingeben. Leere Felder übernehmen den Standardwert.';

  @override
  String get invalidLimit => '1 bis 4.294.967.295 Tokens eingeben.';

  @override
  String get usageAlias => 'Nutzungsalias';

  @override
  String get usageAliasHelp =>
      'Die Nutzung wird bei allen Anbietern unter dieser Modell-ID gruppiert. Jede Anfrage behält ihren Preis. Zum Entfernen das Feld leeren.';

  @override
  String get largestWindow => 'Größtes Kontextfenster der Mitglieder';

  @override
  String get smallestWindow => 'Kleinstes Kontextfenster der Mitglieder';

  @override
  String get fixedWindow => 'Eigenes Kontextfenster';

  @override
  String get compactAt => 'Komprimieren ab (Tokens)';

  @override
  String get longConversations => 'Lange Unterhaltungen';

  @override
  String get compactHelp =>
      'Schwellen für Modelle, Anbieter und Gruppen haben Vorrang. Bei automatischer gemeinsamer Regel nutzt Grok Build seine eigene Vorgabe. Wenden Sie Profile erneut an, um die Clientdateien zu aktualisieren.';

  @override
  String get compactPolicy => 'Komprimierung';

  @override
  String get sharedPolicy => 'Gemeinsame Regel';

  @override
  String get compactPercent => 'Fensterbelegung vor Komprimierung (%)';

  @override
  String get percentRange => 'Ganze Zahl von 1 bis 100 eingeben.';

  @override
  String get defaultWindow => 'Standardfenster des Katalogs';

  @override
  String get fullWindow => 'Gesamtes verfügbares Fenster';

  @override
  String get clientWindows => 'Kontextfenster pro Client';

  @override
  String get clientWindowsHelp =>
      'Angezeigte Fenster je Client festlegen. Leer lassen für den Standardwert. Profile erneut anwenden, um ihre Dateien zu aktualisieren.';

  @override
  String get catalogRates => 'Katalogpreise';

  @override
  String get otelExport => 'OTLP-Export';

  @override
  String get gatewayKeys => 'Gateway-Schlüssel';

  @override
  String get keyAdd => 'Schlüssel hinzufügen';

  @override
  String get keyGroups => 'Kontogruppen';

  @override
  String get keyGroupExport => 'Verschlüsselte Sicherung exportieren';

  @override
  String get keyGroupImport => 'Verschlüsselte Sicherung importieren';

  @override
  String get keyGroupSync => 'Kontogruppen synchronisieren';

  @override
  String get keyGroupLocal => 'Änderungen auf diesem Gerät';

  @override
  String get keyGroupRemote => 'Änderungen im Remotespeicher';

  @override
  String get keyGroupUnchanged => 'Keine Änderungen';

  @override
  String routeServedModel(String model) {
    return 'Gemeldetes Modell $model';
  }

  @override
  String get keyAddGroup => 'Kontogruppe hinzufügen';

  @override
  String get keyShareQuotas => 'Lokale Kontingentabfragen zulassen';

  @override
  String get keyShareMemory =>
      'Lesen und Schreiben im gemeinsamen Gedächtnis über MCP erlauben';

  @override
  String get keyChatOnly => 'Nur Chatmodelle auflisten';

  @override
  String get shareLan => 'Im lokalen Netzwerk freigeben';

  @override
  String get keyAdmin => 'Gateway-Verwaltung';

  @override
  String get keyAdminLocal => 'Nur dieser Computer';

  @override
  String get keyAdminAny => 'Dieser Computer und das freigegebene Netzwerk';

  @override
  String get keyAdminHelp =>
      'Administratoren können Schlüssel ausstellen, Budgets ändern und Routing- und Kontogruppen bearbeiten.';

  @override
  String get keyReadOnly => 'Nur Lesezugriff';

  @override
  String get keyReadOnlyHelp =>
      'Nur Nutzung, Limits sowie freigegebene Kontingente und Aktivitäten anzeigen. Die Aktivierung entzieht die Rechte zur Verwaltung und Schlüsselausgabe.';

  @override
  String get keyFollow => 'Gateway-Einstellungen verwenden';

  @override
  String get keyServiceTier => 'OpenAI-Servicestufe';

  @override
  String get keyTierFollow => 'Angeforderte Stufe verwenden';

  @override
  String get keyTierStandard => 'Standard';

  @override
  String get keyAliases => 'Modellaliase';

  @override
  String get keyAliasesHelp =>
      'Benennen Sie ein Modell oder eine Gruppe für diesen Schlüssel. Berechtigungen und Budgets gelten weiterhin für das ursprüngliche Ziel.';

  @override
  String get keyAliasAdd => 'Modell oder Gruppe auswählen';

  @override
  String get keyAliasName => 'Name im Client';

  @override
  String get keyAliasInvalid =>
      'Wählen Sie ein erlaubtes Ziel und einen eindeutigen Namen mit bis zu 120 Byte ohne Leerzeichen oder Muster.';

  @override
  String get keyConcurrency => 'Gleichzeitige Anfragen';

  @override
  String get providerLimits => 'Anfragelimits';

  @override
  String get providerLimitsHelp =>
      'Die Limits gelten pro Konto oder API-Schlüssel für alle Modelle zusammen. Leere Felder übernehmen die Vorgaben des Plugins, sofern vorhanden. 0 hebt das Limit auf.';

  @override
  String get providerRpm => 'Anfragen pro Minute';

  @override
  String get providerActiveAccounts => 'Gleichzeitige Konten';

  @override
  String get providerQueueSize => 'Wartende Anfragen';

  @override
  String get providerQueueWait => 'Max. Wartezeit (Sek.)';

  @override
  String get providerOverridesHelp =>
      'Gleichzeitige Anfragen pro Konto oder Schlüssel festlegen. Leer übernimmt das Anbieterlimit, 0 hebt es auf.';

  @override
  String get keyConcurrencyHelp =>
      '1–1.000 eingeben oder für kein Limit leer lassen. Weitere Anfragen warten in der Reihenfolge ihres Eingangs, bis eine Antwort abgeschlossen ist.';

  @override
  String get keySessions => 'Aktive Unterhaltungen';

  @override
  String get keySessionsHelp =>
      '1–1.000 eingeben oder für kein Limit leer lassen. Laufende Unterhaltungen können fortgesetzt werden. Nach 30 Minuten Inaktivität wird der Platz frei.';

  @override
  String get keyTemporary => 'Temporärer Schlüssel';

  @override
  String get keyMinutes => 'Gültigkeit in Minuten (1–43.200)';

  @override
  String get keyExpiry => 'Gültig bis';

  @override
  String get keyParent => 'Ausstellender Schlüssel';

  @override
  String get keyIssuer => 'Ausstellen temporärer Schlüssel erlauben';

  @override
  String get keyIssuerHelp =>
      'Temporäre Schlüssel übernehmen die Berechtigungen und teilen das Budget des ausstellenden Schlüssels. Zusätzliche Limits gelten für jeden Schlüssel einzeln.';

  @override
  String get shareLanHelp =>
      'HTTP auf allen Schnittstellen bereitstellen. Entfernte Clients benötigen einen benannten Gateway-Schlüssel.';

  @override
  String get allowedIps =>
      'Erlaubte IPs oder CIDR-Bereiche, einer pro Zeile (leer für alle)';

  @override
  String get keyExclude => 'Nächste Auswahl ausschließen';

  @override
  String get keyNoModels => 'Alle Modelle sperren';

  @override
  String get keyNoMcp => 'Alle MCP-Server sperren';

  @override
  String get mcpRouterHelp =>
      'Authentifizierte Clients können Werkzeuge und lokale Befehle ausführen. Begrenzen Sie den Zugriff je Schlüssel. Beim Speichern werden unterstützte Projekte aktualisiert. Das Routing erfordert einen festen Port.';

  @override
  String get keyLimits => 'Nutzungslimits';

  @override
  String get keyResetLimit => 'Nutzung zurücksetzen';

  @override
  String get keyAddLimit => 'Limit hinzufügen';

  @override
  String keyReserved(String amount) {
    return 'Reserviert $amount';
  }

  @override
  String get keyAccountWindow => 'Kontingentzeitraum des Kontos';

  @override
  String get keyCustom => 'Bestehender Clientschlüssel (optional)';

  @override
  String get keyCustomHelp =>
      'Für einen neuen Schlüssel leer lassen. 8–256 druckbare ASCII-Zeichen ohne Leerzeichen oder das Präfix sk-forge- verwenden.';

  @override
  String get keyCountCache => 'Cache-Lesezugriffe zählen';

  @override
  String get keyPeriodHelp =>
      'Zeitraum wählen oder Stunden (5h) oder Tage (10d) eingeben. Token und Kosten können einzeln oder gemeinsam begrenzt werden. Alle Limits gelten gleichzeitig.';

  @override
  String get keyRename => 'Umbenennen';

  @override
  String get rotateKey => 'Schlüssel erneuern';

  @override
  String get rotateKeyHelp =>
      'Der bisherige Schlüssel gilt dann für neue Anfragen nicht mehr.';

  @override
  String get keyAccounts => 'Zugelassene Konten';

  @override
  String get keyAll => 'Uneingeschränkt';

  @override
  String get keyOnce =>
      'Jetzt kopieren. Der Schlüssel wird nur einmal angezeigt.';

  @override
  String get keyScopeHelp =>
      'Eine leere Liste erlaubt alle Einträge. Gruppen gewähren Zugriff über die Gruppe. Kontobeschränkungen gelten auch für Ausweichrouten.';

  @override
  String get otelHelp =>
      'Dauer, Modell- und Anbieter-IDs, Clienttyp, Status, Tokenanzahl und geschätzte Kosten an einen Collector senden. Eingaben, Antworten, Sitzungs-IDs und Kontonamen bleiben lokal.';

  @override
  String get otelEndpoint => 'Basis-URL des Collectors';

  @override
  String get otelInvalid =>
      'HTTP- oder HTTPS-URL ohne Anmeldedaten, Abfrage oder Fragment eingeben.';

  @override
  String get otelMetrics =>
      'Histogramme für Latenz und Tokenanzahl exportieren';

  @override
  String get otelFailures => 'Unvollständige OTLP-Exporte';

  @override
  String get cacheReadPrice => 'Cache lesen';

  @override
  String get cacheWritePrice => 'Cache schreiben';

  @override
  String get cacheWriteHour => 'Cache schreiben (1 Stunde)';

  @override
  String get contextRate => 'Preis für langen Kontext';

  @override
  String get contextAbove => 'Mehr Eingabetokens als';

  @override
  String get invalidPriceThreshold =>
      'Eine positive ganze Zahl eingeben, die keine andere Stufe verwendet.';

  @override
  String get priceStart => 'Beginn';

  @override
  String get priceEnd => 'Ende';

  @override
  String get priceMultiplier => 'Preisfaktor';

  @override
  String get priceWindow => 'Tarifzeitraum (UTC)';

  @override
  String get priceWindowHelp =>
      'Der erste passende Zeitraum multipliziert den Anbietertarif. Leere Felder gelten für alle Tage oder Modelle. Über Mitternacht zählt der Starttag.';

  @override
  String get tokenReasoning => 'Denkprozess';

  @override
  String get estimatedCost => 'Geschätzte Kosten';

  @override
  String get usageBreakdown => 'Verbrauchsdetails';

  @override
  String get bySession => 'Nach Sitzung';

  @override
  String get byAccount => 'Nach Anbieter und Konto';

  @override
  String get byModel => 'Nach Modell';

  @override
  String get contextUsed => 'Kontextbelegung';

  @override
  String get affinityDefault => 'Anbietereinstellungen verwenden';

  @override
  String get affinityTurn => 'Route für eine Runde beibehalten';

  @override
  String get affinityStrict => 'Route beibehalten oder Fehler melden';

  @override
  String get usageHistory => 'Lokaler Verbrauchsverlauf';

  @override
  String get syncUsage => 'Verbrauch synchronisieren';

  @override
  String get syncUsageHelp =>
      'Aktivieren Sie zuerst den lokalen Verbrauchsverlauf. WebDAV oder S3 speichert verschlüsselte Tagesdateien 90 Tage lang. Geteilt werden API-Anbieter, Modelle, Clientnamen, Zeiten, Status, Tokenzahlen, Kosten und Kontingentwerte. Persönliche Abos, Prompts, Schlüssel und Sitzungen bleiben lokal.';

  @override
  String get sharedUsage => 'Geräteübergreifender Verbrauch';

  @override
  String get byDevice => 'Nach Gerät';

  @override
  String get thisDevice => 'Dieses Gerät';

  @override
  String get quotaHistory => 'Kontingentverlauf';

  @override
  String get noQuotaHistory => 'Keine Kontingentwerte in den letzten 45 Tagen.';

  @override
  String get usageHistoryHelp =>
      'Anfragemetadaten und Tokenzahl 30 Tage speichern. Sitzungs-IDs werden gehasht.';

  @override
  String usageDays(int days) {
    return 'Letzte $days Tage';
  }

  @override
  String usageCounts(int requests, int retried, int failed, int cancelled) {
    return '$requests Anfragen · $retried nach Wiederholung erfolgreich · $failed fehlgeschlagen · $cancelled abgebrochen';
  }

  @override
  String get usageIncomplete => 'Fehlende oder unlesbare Einträge';

  @override
  String get usageOther => 'Weitere Einträge';

  @override
  String routeBodyError(String kind) {
    String _temp0 = intl.Intl.selectLogic(kind, {
      'cancelled': 'Antwort abgebrochen',
      'incomplete': 'Unvollständige Antwort',
      'other': 'Antwort fehlgeschlagen',
    });
    return '$_temp0';
  }

  @override
  String get byProviderKey => 'Nach Anbieterschlüssel';

  @override
  String get byDay => 'Nach Tag';

  @override
  String get restoreRedactions =>
      'Maskierte Werte in Antworten und Werkzeugargumenten wiederherstellen';

  @override
  String get memberWeight => 'Gewicht des Mitglieds';

  @override
  String get invalidWeight => 'Ganze Zahl von 1 bis 1000 eingeben.';

  @override
  String get providers => 'Anbieter';

  @override
  String get routes => 'Routen';

  @override
  String get groups => 'Routengruppen';

  @override
  String get gateway => 'Gateway';

  @override
  String get language => 'Sprache';

  @override
  String get systemLanguage => 'Systemsprache';

  @override
  String confirmRemove(String value) {
    return '$value entfernen?';
  }

  @override
  String get cancel => 'Abbrechen';

  @override
  String get remove => 'Entfernen';

  @override
  String get save => 'Speichern';

  @override
  String get webLogin => 'Web-Anmeldung';

  @override
  String get webSignOut => 'Abmelden';

  @override
  String get webSwitchAccount => 'Konto wechseln';

  @override
  String get loginHelp =>
      'Melden Sie sich in Chrome an und bestätigen Sie die Anmeldung hier.';

  @override
  String get doubaoLoginHelp =>
      'Melden Sie sich in Chrome bei Doubao an und bestätigen Sie die Anmeldung hier. Chrome bleibt anschließend mit dieser Sitzung im Hintergrund geöffnet.';

  @override
  String get doubaoLoginVerified =>
      'Doubao-Anmeldung bestätigt. Die Chrome-Sitzung läuft im Hintergrund.';

  @override
  String get closeLogin => 'Anmeldung prüfen';

  @override
  String get webLoginVerified => 'Web-Anmeldung bestätigt';

  @override
  String webLoginCatalogWarning(String reason) {
    return 'Anmeldung bestätigt. Modelle konnten nicht geladen werden: $reason';
  }

  @override
  String get chatgptSubscription => 'ChatGPT-Abo · Codex';

  @override
  String get chatgptSubscriptionHelp =>
      'Melde dich über Codex an, um ChatGPT auf diesem Gerät zu verwenden. Benannte Gateway-Schlüssel haben keinen Zugriff auf das Konto.';

  @override
  String get chatgptConnect => 'ChatGPT verbinden';

  @override
  String get codexLocalFound => 'ChatGPT-Anmeldung in Codex erkannt';

  @override
  String get codexLocalAdd => 'Vorhandenes Abo hinzufügen';

  @override
  String get codexLocalLinked => 'Mit lokalem Codex verbunden';

  @override
  String get codexLocalHelp =>
      'Nur der lokale Besitzer kann das ChatGPT-Kontingent von Codex nutzen. Beim Trennen bleibst du in Codex angemeldet.';

  @override
  String get codexLocalUnavailable =>
      'Das verbundene Konto wurde gewechselt oder abgemeldet. Melde dich erneut in Codex an oder trenne die Verbindung, um das aktuelle Konto hinzuzufügen.';

  @override
  String get codexLocalMissing =>
      'Keine ChatGPT-Anmeldung erkannt. Melde dich in Codex an und lade neu oder melde dich hier separat an.';

  @override
  String get codexLocalCheckFailed =>
      'Die Codex-Anmeldung konnte nicht geprüft werden. Lade neu oder melde dich hier separat an.';

  @override
  String get chatgptConnected =>
      'Ein lokales Codex-Profil ist eingerichtet. Aktualisiere die Modellliste, um den Zugriff zu prüfen.';

  @override
  String get chatgptDeviceHelp =>
      'Öffne die Bestätigungsadresse auf einem vertrauenswürdigen Gerät und gib diesen Einmalcode ein. Crabforge erkennt die Anmeldung automatisch.';

  @override
  String get chatgptBrowserHelp =>
      'Schließe die Anmeldung auf der Website von OpenAI ab. Crabforge erkennt die Anmeldung automatisch.';

  @override
  String get chatgptUseDeviceCode => 'Gerätecode verwenden';

  @override
  String get chatgptOpenVerification => 'OpenAI-Anmeldung öffnen';

  @override
  String get antigravitySubscriptionHelp =>
      'Verwende dein Google-Konto in der offiziellen CLI. Wähle für Gateway-Modelle in der Schnelleinrichtung Antigravity CLI aus.';

  @override
  String get agyDisconnectProfile => 'Vom bisherigen Profil abmelden';

  @override
  String get planConsole => 'Abo-Konsole öffnen';

  @override
  String get chatgptCopyUrl => 'Bestätigungsadresse kopieren';

  @override
  String get chatgptCopyCode => 'Gerätecode kopieren';

  @override
  String get chatgptDisconnect => 'Abmelden';

  @override
  String get mcpAddExecutable => 'Lokales Programm hinzufügen';

  @override
  String get duplicateGroup => 'Diese Gruppen-ID ist bereits vergeben.';

  @override
  String get addProvider => 'Anbieter hinzufügen';

  @override
  String get newGroup => 'Neue Gruppe';

  @override
  String get routingTemplates => 'Routingvorlagen';

  @override
  String get templateHelp =>
      'Die Gruppe folgt dem Katalog, bis Sie Mitglieder, Strategie, Regeln oder Klassifikator ändern.';

  @override
  String get templateName => 'Gruppenname (optional)';

  @override
  String get templateClassifier => 'Klassifikator';

  @override
  String get templateSmart => 'Modell nach Aufgabenkomplexität wählen';

  @override
  String get templateThrifty =>
      'Kostengünstig beginnen, bei hohem Denkaufwand wechseln';

  @override
  String get templateSteady => 'Bei Ausfällen den Anbieter wechseln';

  @override
  String get templatePlan => 'Abos und Tokenkontingente zuerst nutzen';

  @override
  String get templateFast => 'Schnellsten Anbieter zuerst nutzen';

  @override
  String get templateEven => 'Anbieter desselben Modells abwechseln';

  @override
  String get templateNeedsProviders =>
      'Fügen Sie Chatmodelle von mindestens zwei Anbietern hinzu.';

  @override
  String get templateNeedsCheap =>
      'Fügen Sie ein günstigeres Chatmodell hinzu.';

  @override
  String get templateNeedsPlan =>
      'Fügen Sie ein Abo oder einen Tokentarif hinzu.';

  @override
  String get templateNeedsClassifier =>
      'Fügen Sie ein Modell für die Klassifizierung hinzu.';

  @override
  String get stopToEdit =>
      'Zum Bearbeiten der Konfiguration das Gateway anhalten.';

  @override
  String get reload => 'Neu laden';

  @override
  String get reloadConfig => 'Konfiguration neu laden';

  @override
  String providerCount(int count) {
    return 'Anbieter: $count';
  }

  @override
  String presetCount(int count) {
    return 'Aus $count API-Vorlagen wählen oder eine eigene Basis-URL eingeben.';
  }

  @override
  String get providerHelp =>
      'Eine Upstream-URL und Modell-ID hinzufügen, um Anfragen zu ermöglichen.';

  @override
  String get providerPresets => 'API-Anbieter';

  @override
  String get searchProviders => 'Konfigurierte Anbieter suchen';

  @override
  String get noMatchingProviders => 'Keine passenden Anbieter gefunden.';

  @override
  String providerModelCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count Modelle',
      one: '1 Modell',
    );
    return '$_temp0';
  }

  @override
  String providerRouting(String id) {
    return 'Anfragen über $id leiten';
  }

  @override
  String get webVerifiedStatus => 'Anmeldung bestätigt';

  @override
  String get removeProvider => 'Anbieter entfernen';

  @override
  String get webProviders => 'Browser-Proxy';

  @override
  String get directApi => 'Direkte API-Anbindung';

  @override
  String get directApiHelp =>
      'Verwenden Sie für reguläre Gateway-Anfragen die veröffentlichte API des Anbieters. API-Zugangsdaten und Abrechnung werden separat vom Webkonto verwaltet.';

  @override
  String get webHelp =>
      'Installiere Chrome und den passenden ChromeDriver. Füge einen Webanbieter hinzu, bestätige die Anmeldung und kopiere die Basis-URL und den Schlüssel im Gateway.';

  @override
  String get webPendingAuthorization =>
      'Für die Einbindung der Webversionen von Doubao, Qwen und Tencent Yuanbao ist die Genehmigung der Anbieter erforderlich.';

  @override
  String get doubaoBrand => 'Doubao';

  @override
  String get qwenBrand => 'Qwen';

  @override
  String get yuanbaoBrand => 'Tencent Yuanbao';

  @override
  String openOfficialWebSite(String site) {
    return 'Website von $site öffnen';
  }

  @override
  String get webApiBase => 'Basis-URL des Browser-Proxys';

  @override
  String get copyWebApiBase => 'Basis-URL des Browser-Proxys kopieren';

  @override
  String get importOfflineModel => 'GGUF-Modell importieren';

  @override
  String get localAgent => 'Lokaler Agent';

  @override
  String get localAgentSetup =>
      'Wähle Skills oder einen Ordner, die der Agent in dieser Sitzung lesen darf.';

  @override
  String get localAgentFolder => 'Ordner für Lesezugriff auswählen';

  @override
  String get localAgentSkillLabel => 'Skills';

  @override
  String get localAgentBegin => 'Sitzung starten';

  @override
  String get localAgentReset => 'Neue Sitzung';

  @override
  String get localAgentPrompt => 'Nachricht an den lokalen Agenten';

  @override
  String get localAgentWebModel => 'Modell für Webanfragen';

  @override
  String get localAgentWebPrimaryHelp =>
      'Diese Website kann die Unterhaltung sowie Ergebnisse aus den unten freigegebenen Dateien und Skills erhalten.';

  @override
  String get localAgentWebOff => 'Aus';

  @override
  String get localAgentWebHelp =>
      'Beginne eine Nachricht mit /web, um nur diese Frage an die gewählte Website zu senden.';

  @override
  String get localAgentWebHint => '/web deine Frage';

  @override
  String get agentReview => 'Webprüfung';

  @override
  String get agentReviewGoal => 'Prüfziel';

  @override
  String get agentReviewExcerpt => 'Codeausschnitt';

  @override
  String get agentReviewFormat => 'Antwortformat (optional)';

  @override
  String get agentReviewPrivacy =>
      'Vor dem Kopieren die bereinigte Vorschau prüfen und selbst im Browser senden. Anmeldedaten werden nicht ausgelesen.';

  @override
  String get agentReviewCopy => 'Anfrage kopieren';

  @override
  String get agentReviewReply => 'Webantwort einfügen';

  @override
  String get agentReviewImport => 'Importieren und fortfahren';

  @override
  String get agentReviewSkip => 'Webprüfung überspringen';

  @override
  String get agentReviewDiscard => 'Prüfung verwerfen';

  @override
  String get agentReviewPause => 'Pausieren';

  @override
  String get agentReviewResume => 'Modell erneut anfragen';

  @override
  String get agentReviewSaved =>
      'Antwort lokal gespeichert. Ein neuer Versuch kann Kosten verursachen.';

  @override
  String get agentReviewContext =>
      'Lokal verschlüsselt. Beim Fortfahren erhält das gewählte Modell die Anfrage und den Sitzungskontext.';

  @override
  String get localAgentSend => 'Senden';

  @override
  String get localAgentStop => 'Antwort stoppen';

  @override
  String get localAgentOutputLimit =>
      'Das Modell hat sein Ausgabelimit erreicht.';

  @override
  String get localAgentYou => 'Du';

  @override
  String get localAgentClose => 'Sitzung schließen';

  @override
  String get offlineModelId => 'Modell-ID';

  @override
  String webSite(String value) {
    return '$value Web';
  }

  @override
  String get groupNeedsProvider =>
      'Vor dem Erstellen einer Routengruppe einen Anbieter und ein Modell hinzufügen.';

  @override
  String get groupHelp =>
      'Mitglieder nach Priorität hinzufügen. Bei Ratenbegrenzung oder Serverfehlern versucht das Gateway das nächste Mitglied.';

  @override
  String get removeGroup => 'Gruppe entfernen';

  @override
  String recentAttempts(int count) {
    return 'Letzte Upstream-Versuche: $count';
  }

  @override
  String get historyLimit => 'Aktueller Gateway-Prozess · letzte 128 Versuche';

  @override
  String get routeAwaiting => 'Warten auf den Anbieter';

  @override
  String get routeCancelled => 'Vor der Antwort abgebrochen';

  @override
  String get routeUnknownClient => 'Unbekannter Client';

  @override
  String routeElapsed(int milliseconds) {
    return '$milliseconds ms';
  }

  @override
  String get waiting => 'Warten auf eine Clientanfrage.';

  @override
  String get historyHelp => 'Gateway starten, um den Routenverlauf zu sehen.';

  @override
  String get running => 'Gateway aktiv';

  @override
  String get stopped => 'Gateway angehalten';

  @override
  String get stop => 'Gateway anhalten';

  @override
  String get start => 'Gateway starten';

  @override
  String get keyCopied => 'Gateway-Schlüssel kopiert';

  @override
  String get copyKey => 'Clientschlüssel kopieren';

  @override
  String get networkSettings => 'Netzwerkeinstellungen';

  @override
  String get browserOrigins => 'Erlaubte Browser-Ursprünge (einer pro Zeile)';

  @override
  String get localPeer => 'Lokale Peer-ID';

  @override
  String get copyPeer => 'Peer-ID kopieren';

  @override
  String get peerCopied => 'Peer-ID kopiert';

  @override
  String get listenAddress => 'Lauschadresse';

  @override
  String get disabled => 'Deaktiviert';

  @override
  String get trustedPeers => 'Vertrauenswürdige Peers';

  @override
  String get clients => 'Clientverbindungen';

  @override
  String get clientPicker => 'Client';

  @override
  String get clientAddressPending =>
      'Starten Sie das Gateway, um die Adresse dieses Clients zu erhalten.';

  @override
  String get clientSettings => 'Client-Einstellungen';

  @override
  String get clientResources => 'Lokale Ressourcen';

  @override
  String get supportedClients => 'Client-Profile';

  @override
  String get noProviderModels => 'Keine Modelle konfiguriert';

  @override
  String get noMatchingAttempts => 'Keine Anfragen entsprechen Ihrer Suche.';

  @override
  String get routeRequests => 'Erfasste Anfragen';

  @override
  String get routeInProgress => 'In Bearbeitung';

  @override
  String get routeAdditionalAttempts => 'Weitere Versuche';

  @override
  String get routeFailedRequests => 'Fehlgeschlagene Anfragen';

  @override
  String get agentRoot => 'API-Stammadresse des Agenten';

  @override
  String get copyRoot => 'Stammadresse kopieren';

  @override
  String get rootCopied => 'Stammadresse kopiert';

  @override
  String get agentHelp =>
      'Für Chat Completions und Responses /v1 anhängen. Im Routenverlauf erscheint der gewählte Agent.';

  @override
  String get tunnel => 'Tunnel zum entfernten Gateway';

  @override
  String get disconnected => 'Getrennt';

  @override
  String get connect => 'Verbinden';

  @override
  String get disconnect => 'Trennen';

  @override
  String get apiBase => 'API-Basis-URL';

  @override
  String get copyBase => 'Basis-URL kopieren';

  @override
  String get baseCopied => 'API-Basis-URL kopiert';

  @override
  String get changed =>
      'Anbietereinstellungen geändert. Modelle erneut abrufen.';

  @override
  String get catalogRefreshInterval =>
      'Aktualisierungsintervall der Modellliste';

  @override
  String get catalogAutoInclude =>
      'Modelle nach diesen Regeln automatisch aufnehmen';

  @override
  String modelsRead(int count) {
    return 'Gefundene Modelle: $count. Die Liste lässt sich vor dem Speichern bearbeiten.';
  }

  @override
  String get presetLoaded =>
      'Vorlagenmodelle geladen. Liste an die Kontoberechtigungen anpassen.';

  @override
  String get editProvider => 'Anbieter bearbeiten';

  @override
  String get searchPresets => 'Vorlagen nach Namen suchen';

  @override
  String get providerId => 'Anbieter-ID';

  @override
  String get renameProvider => 'Anbieter umbenennen';

  @override
  String get keyEnv => 'Umgebungsvariable für den API-Schlüssel';

  @override
  String get keyHint => 'Optional für lokale Dienste oder Bedrock mit AWS IAM';

  @override
  String get resourceRoot => 'Stammadresse der Ressource';

  @override
  String get modelIds => 'Upstream-Modell-IDs, eine pro Zeile';

  @override
  String get providerFallback =>
      'Ersatzmodelle oder Gruppen, in Reihenfolge, eines pro Zeile';

  @override
  String get allowProviderFallback =>
      'Ersatzanfragen anderer Anbieter annehmen';

  @override
  String protocolBase(String value) {
    return 'Basis-URL für $value';
  }

  @override
  String get catalogUrl => 'Modellkatalog-URL (optional)';

  @override
  String get catalogHint => 'Leer lassen für den Standardkatalog des Anbieters';

  @override
  String get readingModels => 'Modelle werden geladen';

  @override
  String get readModels => 'Modellkatalog laden';

  @override
  String get requiredField => 'Dieses Feld ist erforderlich.';

  @override
  String get createGroup => 'Routengruppe erstellen';

  @override
  String get editGroup => 'Routengruppe bearbeiten';

  @override
  String get groupId => 'Routengruppen-ID';

  @override
  String get raisePriority => 'Priorität erhöhen';

  @override
  String get removeMember => 'Mitglied entfernen';

  @override
  String get addCandidate => 'Kandidatenmodell hinzufügen';

  @override
  String get connectRemote => 'Mit entferntem Gateway verbinden';

  @override
  String get remoteQuic => 'Entfernte QUIC-Adresse (mit /p2p/PeerID)';

  @override
  String get localTunnel => 'Lokale Tunnel-Lauschadresse';

  @override
  String get tunnelHelp =>
      'Diese Peer-ID am entfernten Gateway zulassen. Clients am lokalen Tunnel verwenden den entfernten Gateway-Schlüssel.';

  @override
  String get loopback => 'HTTP-Loopback-Adresse';

  @override
  String get peerListen => 'P2P-Lauschadresse (leer zum Deaktivieren)';

  @override
  String get allowedPeers => 'Erlaubte Peer-IDs, eine pro Zeile';

  @override
  String get rotateMembers => 'Erstes Mitglied abwechseln';
}
