// ignore: unused_import
import 'package:intl/intl.dart' as intl;

import 'app_localizations.dart';

// ignore_for_file: type=lint

/// The translations for Spanish Castilian (`es`).
class AppLocalizationsEs extends AppLocalizations {
  AppLocalizationsEs([String locale = 'es']) : super(locale);

  @override
  String get subscriptionUsage => 'Uso de la suscripción';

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
  String get requestRedaction => 'Ocultar datos en solicitudes salientes';

  @override
  String get requestRedactionHelp =>
      'Mask common API keys, bearer tokens, private keys and email addresses in JSON before forwarding. Multipart uploads are disabled while redaction is on.';

  @override
  String get requestRedactionRunning =>
      'Stop the gateway to change redaction settings.';

  @override
  String get noSubscriptionUsage =>
      'No se han comunicado periodos de uso para esta clave.';

  @override
  String quotaUsed(String amount) {
    return '$amount utilizado';
  }

  @override
  String quotaBalance(String amount) {
    return 'Saldo restante: $amount';
  }

  @override
  String quotaReset(String time) {
    return 'Se restablece el $time';
  }

  @override
  String get quotaSeparate => 'Cuota independiente o cobro por exceso';

  @override
  String quotaWindow(String kind) {
    String _temp0 = intl.Intl.selectLogic(kind, {
      'allowance': 'Cuota',
      'month': 'Mes',
      'session': 'Límite de sesión',
      'extra': 'Uso adicional',
      'monthly': 'Créditos mensuales',
      'purchased': 'Créditos comprados',
      'free': 'Créditos gratuitos',
      'credits': 'créditos',
      'videos': 'vídeos',
      'other': 'Cuota',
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
  String get memorySync => 'Sincronizar la memoria';

  @override
  String get backupBucket => 'Bucket de S3 y carpeta';

  @override
  String get backupAzureContainer => 'Cuenta, contenedor y carpeta de Azure';

  @override
  String get backupAzureEndpoint =>
      'URL del punto de conexión de Blob (opcional)';

  @override
  String get backupAzureCredential =>
      'URL de SAS del contenedor, token de SAS o clave de cuenta';

  @override
  String get backupEndpoint => 'URL del servicio (opcional para AWS)';

  @override
  String get backupRegion => 'Región de firma (opcional)';

  @override
  String get backupPathStyle =>
      'Incluir el nombre del bucket en la ruta de la URL';

  @override
  String get backupAccessKey => 'ID de clave de acceso';

  @override
  String get backupSecretKey => 'Clave de acceso secreta';

  @override
  String get backupRepository => 'Repositorio privado de GitHub y carpeta';

  @override
  String get backupBranch => 'Rama (opcional)';

  @override
  String get backupToken =>
      'Token con permisos de lectura y escritura de contenido';

  @override
  String get memorySyncUrl => 'URL de la carpeta o copia de seguridad WebDAV';

  @override
  String get memorySyncUser => 'Usuario de WebDAV (opcional)';

  @override
  String get memorySyncPassword => 'Contraseña de WebDAV';

  @override
  String get memorySyncPassphrase => 'Frase de contraseña de la copia';

  @override
  String get memorySyncPreview => 'Vista previa';

  @override
  String get memorySyncApply => 'Sincronizar';

  @override
  String get memorySyncComplete => 'Sincronización completada';

  @override
  String memorySyncChanges(
    String downloaded,
    String updated,
    String removed,
    String uploaded,
  ) {
    return 'Descargar $downloaded · Actualizar $updated · Eliminar $removed · Subir $uploaded';
  }

  @override
  String get memoryTidy => 'Organización nocturna de la memoria';

  @override
  String get memoryTidyHelp =>
      'Si está activada, la organización comienza después de las 3:00 de la madrugada, hora local. La pasarela envía las memorias a la ruta de modelo elegida para detectar duplicados y notas obsoletas. Las memorias escritas a mano o fijadas están protegidas.';

  @override
  String get memoryTidyRun => 'Organizar ahora';

  @override
  String get memoryTidyUndo => 'Deshacer la última organización';

  @override
  String memoryTidyChanged(String count) {
    return 'Memorias modificadas ($count)';
  }

  @override
  String memoryTidyRestored(String count) {
    return 'Cambios deshechos ($count)';
  }

  @override
  String get interfaceFont => 'Fuente de la interfaz';

  @override
  String get importSlashCommands => 'Importar comandos de barra';

  @override
  String get commandImportSource =>
      'Archivo Markdown o TOML, carpeta local o URL de Git';

  @override
  String get commandChooseFile => 'Elegir archivo de comando';

  @override
  String get projectHookAssignment => 'Editar asignación del hook al proyecto';

  @override
  String get sharedSubagents => 'Subagentes compartidos';

  @override
  String get importSubagents => 'Importar subagentes';

  @override
  String get subagentImportSource =>
      'Archivo Markdown, carpeta local o URL de Git';

  @override
  String get subagentChooseFile => 'Elegir archivo Markdown';

  @override
  String get subagentChooseFolder => 'Elegir carpeta de origen';

  @override
  String get subagentScanSource => 'Examinar el origen';

  @override
  String get subagentImportTruncated =>
      'Solo se examinó parte del origen. Elige una carpeta más pequeña para ver más archivos.';

  @override
  String subagentImportStatus(String status) {
    String _temp0 = intl.Intl.selectLogic(status, {
      'update': 'Actualización disponible',
      'unchanged': 'Ya importado',
      'edited': 'Se conservan los cambios locales',
      'other': '',
    });
    return '$_temp0';
  }

  @override
  String get findNativeResources => 'Buscar archivos existentes';

  @override
  String get noNativeResources => 'No se encontraron archivos existentes';

  @override
  String get nativeResourceScanLimit =>
      'Se muestran los primeros 512 archivos encontrados.';

  @override
  String get adoptResourceDetails =>
      'Crabforge gestionará este archivo en su ubicación actual. Al retirar la asignación al cliente, se puede eliminar el archivo si sigue intacto.';

  @override
  String get agentSubagents => 'Subagentes';

  @override
  String get agentCommands => 'Comandos de barra';

  @override
  String get addSubagent => 'Añadir subagente';

  @override
  String get addSlashCommand => 'Añadir comando de barra';

  @override
  String get resourceUserScope => 'Perfiles de usuario';

  @override
  String get noAgentResources => 'No hay entradas guardadas';

  @override
  String get resourcePlacements => 'Detalles de publicación';

  @override
  String get agentResourceName => 'Nombre';

  @override
  String get agentResourceDescription => 'Descripción';

  @override
  String get agentResourcePrompt => 'Instrucción';

  @override
  String get resourceSkillNames => 'Nombres de habilidades, uno por línea';

  @override
  String get resourceMcpNames => 'Nombres de servidores MCP, uno por línea';

  @override
  String get commandArgumentHelp =>
      'Usa \$ARGUMENTS para todos los argumentos y \$1, \$2, etc. para argumentos individuales en clientes compatibles.';

  @override
  String get agentHooks => 'Hooks';

  @override
  String get addHook => 'Añadir hook';

  @override
  String get editHook => 'Editar hook';

  @override
  String get adoptHook => 'Adoptar hook';

  @override
  String get noHooks => 'No hay hooks guardados';

  @override
  String get installedHooks => 'Hooks de la configuración de clientes';

  @override
  String get removeInstalledHook => 'Quitar hook instalado';

  @override
  String get hookBackups => 'Copias de seguridad de hooks';

  @override
  String get restoreHookBackup => 'Restaurar copia del hook';

  @override
  String get hookBackupRestored => 'Restaurado';

  @override
  String get hookBackupChanged => 'La configuración del cliente cambió';

  @override
  String get hookBackupUnavailable => 'Perfil o archivo original no disponible';

  @override
  String get hookName => 'Nombre del hook';

  @override
  String get hookDescription => 'Descripción (opcional)';

  @override
  String get hookEvent => 'Evento';

  @override
  String get hookMatcher => 'Filtro';

  @override
  String get hookAllTools => 'Todas las herramientas';

  @override
  String get hookShellTool => 'Comandos de shell';

  @override
  String get hookEditTool => 'Edición de archivos';

  @override
  String get hookCommand => 'Comando que ejecuta el cliente';

  @override
  String get hookTimeout => 'Tiempo límite en segundos (opcional)';

  @override
  String get hookTurnEnd => 'Fin del turno';

  @override
  String get hookAfterTool => 'Después de usar la herramienta';

  @override
  String get hookBeforeTool => 'Antes de usar la herramienta';

  @override
  String get hookPrompt => 'Envío del mensaje';

  @override
  String get hookSessionStart => 'Inicio de sesión';

  @override
  String get hookExisting => 'Ya existe un hook idéntico';

  @override
  String get hookConflict => 'Se conservaron los hooks existentes';

  @override
  String get agentEnvironment => 'Variables de entorno';

  @override
  String get noEnvironmentVariables => 'No hay variables guardadas';

  @override
  String get addVariable => 'Añadir variable';

  @override
  String get editVariable => 'Editar variable';

  @override
  String get variableName => 'Nombre de la variable';

  @override
  String get variableValue => 'Valor';

  @override
  String get showVariableValue => 'Mostrar valor';

  @override
  String get hideVariableValue => 'Ocultar valor';

  @override
  String get nativeVariableExists => 'Ya configurada';

  @override
  String get nativeVariableConflict => 'Se conservó el valor existente';

  @override
  String get memoryLibrary => 'Memoria';

  @override
  String get agentRules => 'Reglas';

  @override
  String get agentSkills => 'Habilidades';

  @override
  String get importSkill => 'Importar habilidad';

  @override
  String get applySkills => 'Aplicar habilidades';

  @override
  String get noSkills => 'No hay habilidades importadas';

  @override
  String get editSkill => 'Editar asignaciones de la habilidad';

  @override
  String get skillSourceFolder => 'Carpeta local o URL de Git';

  @override
  String get checkSkillUpdate => 'Buscar actualizaciones';

  @override
  String get browseRepositorySkills => 'Explorar habilidades del origen';

  @override
  String get noRepositorySkills =>
      'No se encontraron más habilidades en este origen.';

  @override
  String get dismissSkillCandidate => 'Ocultar habilidad';

  @override
  String get skillUpToDate => 'Los archivos de la habilidad están al día.';

  @override
  String get skillUpdateAvailable =>
      'Hay archivos nuevos. Vuelve a importarlos para aplicarlos.';

  @override
  String get skillRemovedUpstream =>
      'La carpeta seleccionada ya no contiene SKILL.md.';

  @override
  String get installedSkills => 'Habilidades instaladas';

  @override
  String get adoptSkill => 'Gestionar en Crabforge';

  @override
  String get adoptSkillHint =>
      'Crabforge guardará una copia de los archivos y gestionará esta carpeta. Al quitar la asignación, se podrá eliminar la carpeta si sigue intacta.';

  @override
  String get mcpLibrary => 'Biblioteca de MCP';

  @override
  String get assignMcpServer => 'Asignar a este proyecto';

  @override
  String get unassignMcpServer => 'Quitar la asignación de este proyecto';

  @override
  String get syncMcpLibrary => 'Sincronizar asignaciones';

  @override
  String get refreshSkill => 'Volver a importar archivos';

  @override
  String get projectMcp => 'MCP del proyecto';

  @override
  String get addMcpServer => 'Añadir servidor MCP';

  @override
  String get editMcpServer => 'Editar servidor MCP';

  @override
  String get noMcpServers => 'No hay servidores MCP configurados';

  @override
  String get mcpServerName => 'Nombre del servidor';

  @override
  String get mcpShared => 'Usar el enrutador MCP cuando esté activo';

  @override
  String get mcpOnDemand =>
      'Si hay más de 10 herramientas, cargarlas bajo demanda en clientes sin búsqueda';

  @override
  String get mcpSessionAgents =>
      'Permitir que los clientes MCP locales busquen y lean las conversaciones y los resultados de herramientas de estos agentes';

  @override
  String get mcpKeepAlive => 'Mantener el servidor activo aunque no se use';

  @override
  String get mcpIdle => 'Tiempo de inactividad en segundos';

  @override
  String get mcpDisabledTools =>
      'Herramientas desactivadas, separadas por comas';

  @override
  String get addRule => 'Añadir regla';

  @override
  String get editRule => 'Editar regla';

  @override
  String get syncRules => 'Aplicar reglas';

  @override
  String get noRules => 'No hay reglas guardadas';

  @override
  String get ruleName => 'Nombre de la regla';

  @override
  String get ruleBody => 'Instrucciones en Markdown';

  @override
  String get rulePaths => 'Patrones de ruta (opcionales, uno por línea)';

  @override
  String get ruleRequired => 'Este campo es obligatorio.';

  @override
  String ruleStatus(String value) {
    String _temp0 = intl.Intl.selectLogic(value, {
      'applied': 'Aplicada',
      'pending': 'Pendiente',
      'removed': 'Eliminada',
      'conflict': 'Archivo existente conservado',
      'other': 'No se pudo aplicar',
    });
    return '$_temp0';
  }

  @override
  String get agentSessions => 'Sesiones locales';

  @override
  String get allAgents => 'Todos los agentes';

  @override
  String get noAgentSessions => 'No se encontraron sesiones locales';

  @override
  String unreadableSessions(int count) {
    return 'Archivos de sesión ilegibles ($count)';
  }

  @override
  String get copySessionId => 'Copiar ID de sesión';

  @override
  String get sessionWorkingFolder => 'Carpeta de trabajo';

  @override
  String get sessionProfileFolder => 'Carpeta del perfil';

  @override
  String get distillTitle => 'Extraer recuerdos';

  @override
  String get distillPreview =>
      'Revisa los mensajes del usuario antes de enviarlos a la ruta del modelo seleccionado. Los nuevos recuerdos se guardarán para su revisión.';

  @override
  String get distillSend => 'Enviar al modelo';

  @override
  String get distillEmpty => 'No se encontraron nuevos recuerdos candidatos.';

  @override
  String get memorySourceQuote => 'Cita de la sesión';

  @override
  String get agentInstructions => 'Instrucciones del usuario';

  @override
  String get agentMemoryDigest => 'Memoria del usuario';

  @override
  String get agentMemoryDigestHelp =>
      'Al publicar, la memoria global y la de este agente se guardan en sus instrucciones de usuario.';

  @override
  String get autoPublishAgentMemory => 'Publicar la memoria a diario';

  @override
  String get autoPublishAgentMemoryHelp =>
      'Actualiza a diario el resumen de las memorias activas en este archivo mientras se ejecuta la pasarela.';

  @override
  String get agentMemoryDigestEmpty =>
      'No hay recuerdos activos globales ni de este agente para publicar.';

  @override
  String get projectMemory => 'Memoria del proyecto';

  @override
  String get publishMemory => 'Publicar resumen';

  @override
  String get projectMemoryHelp =>
      'El resumen se guarda en las instrucciones del proyecto. Cualquiera con acceso al archivo puede leerlo.';

  @override
  String get projectMemoryEmpty =>
      'Este proyecto no tiene memorias activas que publicar.';

  @override
  String get searchMemories => 'Buscar en la memoria';

  @override
  String get unreadableMemories => 'Archivos de memoria ilegibles';

  @override
  String get noMemoriesFound => 'No hay resultados en la memoria';

  @override
  String get addMemory => 'Añadir a la memoria';

  @override
  String get editMemory => 'Editar memoria';

  @override
  String get memoryScope => 'Ámbito';

  @override
  String get memoryTags => 'Etiquetas, una por línea';

  @override
  String get memoryWhy => 'Motivo (opcional)';

  @override
  String get memoryKindLabel => 'Tipo';

  @override
  String get memoryStateLabel => 'Estado';

  @override
  String get pinMemory => 'Fijar entrada';

  @override
  String memoryKind(String value) {
    String _temp0 = intl.Intl.selectLogic(value, {
      'profile': 'Perfil',
      'preference': 'Preferencia',
      'rule': 'Regla',
      'reference': 'Referencia',
      'fact': 'Hecho',
      'procedure': 'Procedimiento',
      'episode': 'Suceso',
      'other': 'Tipo',
    });
    return '$_temp0';
  }

  @override
  String memoryState(String value) {
    String _temp0 = intl.Intl.selectLogic(value, {
      'active': 'Activo',
      'candidate': 'Pendiente',
      'archived': 'Archivado',
      'superseded': 'Sustituido',
      'other': 'Todos los estados',
    });
    return '$_temp0';
  }

  @override
  String get projectInstructions => 'Instrucciones del proyecto';

  @override
  String get projectFolder => 'Carpeta del proyecto';

  @override
  String get openProject => 'Abrir proyecto';

  @override
  String get restoreInstructions => 'Restaurar la versión anterior';

  @override
  String get relayFallback =>
      'Dirección del circuito de retransmisión alternativo (opcional)';

  @override
  String get listView => 'Vista de lista';

  @override
  String get gridView => 'Vista de cuadrícula';

  @override
  String get gatewayProtocol => 'Protocolo de la pasarela';

  @override
  String get nativeModelProtocol => 'Usar el protocolo nativo de cada modelo';

  @override
  String get roleModels => 'Modelos por rol';

  @override
  String get roleModelId => 'ID del modelo';

  @override
  String get resetRole => 'Restablecer rol';

  @override
  String get syncModelCatalog => 'Sincronizar catálogo de modelos';

  @override
  String get thinkingLevels => 'Niveles de razonamiento';

  @override
  String get sessionThinking => 'Nivel de razonamiento de la sesión';

  @override
  String get mcpVision => 'Reconocimiento de imágenes por MCP';

  @override
  String get mcpWebSearch => 'Búsqueda y lectura de páginas web';

  @override
  String get mcpWebSearchHelp =>
      'Codex puede buscar con el enrutador MCP desactivado. Actívalo para ofrecer ambas herramientas a través de MCP.';

  @override
  String get mcpSearchCount => 'Número de resultados predeterminado';

  @override
  String get mcpMergeSearch => 'Combinar resultados con…';

  @override
  String get mcpFallbackSearch => 'Añadir alternativa…';

  @override
  String get searchFallbackHelp =>
      'Las alternativas se prueban en orden. Si el servicio principal agota su cuota o saldo, o alcanza el límite de solicitudes, y todas las alternativas fallan, la puerta de enlace puede probar hasta dos proveedores autorizados más.';

  @override
  String get searchApiPlan => 'API de búsqueda adicionales';

  @override
  String get searchApiFirst => 'Probar primero las API de búsqueda';

  @override
  String get codexManagedSearch =>
      'Usar la búsqueda de la puerta de enlace para Codex';

  @override
  String get codexManagedSearchHelp =>
      'Usa este plan para consultas en directo aunque el intermediario admita búsquedas. Las cuentas fijadas y las búsquedas en caché o en el índice conservan su ruta original.';

  @override
  String get codexWebRunKeep => 'Conservar la opción del perfil';

  @override
  String get codexWebRunLive => 'Búsqueda en directo';

  @override
  String get codexWebRunCached => 'Solo caché';

  @override
  String get codexWebRunHelp =>
      'Los perfiles nuevos tienen la búsqueda desactivada. La búsqueda en directo usa la puerta de enlace. La búsqueda en caché requiere un intermediario compatible.';

  @override
  String get searchApiOrderHelp =>
      'Si falla la primera opción, la puerta de enlace envía la consulta a la otra. Una búsqueda completada sin resultados finaliza la consulta.';

  @override
  String get mcpOptionalKey => 'opcional';

  @override
  String get mcpKeySelection => 'Selección de claves de API';

  @override
  String get mcpRotateKeys => 'Alternar claves';

  @override
  String get mcpOrderedKeys => 'Usar claves en orden';

  @override
  String get thinkingAuto => 'Automático';

  @override
  String get thinkingMinimal => 'Mínimo';

  @override
  String get thinkingLow => 'Bajo';

  @override
  String get thinkingMedium => 'Medio';

  @override
  String get thinkingHigh => 'Alto';

  @override
  String get thinkingExtraHigh => 'Muy alto';

  @override
  String get thinkingMax => 'Máximo';

  @override
  String get ompProfile => 'Perfil de Oh My Pi';

  @override
  String get advisorSettings => 'Ajustes del asesor';

  @override
  String get advisorReview => 'Cuándo revisar';

  @override
  String get advisorWait => 'Revisiones pendientes antes de esperar';

  @override
  String get advisorWake => 'Gravedad mínima para reanudar';

  @override
  String get inheritSetting => 'Usar el valor predeterminado';

  @override
  String get everyTurn => 'En cada turno';

  @override
  String get runEnd => 'Al finalizar la ejecución';

  @override
  String get allReviews => 'Esperar todas las revisiones';

  @override
  String get minorNote => 'Detalle menor';

  @override
  String get concernNote => 'Motivo de preocupación';

  @override
  String get blockerNote => 'Problema bloqueante';

  @override
  String get memberPatterns => 'Patrones de modelos, uno por línea';

  @override
  String get automaticDistillation => 'Extracción automática de recuerdos';

  @override
  String get automaticDistillationHelp =>
      'Mientras la pasarela está en marcha, Crabforge envía los mensajes del usuario de sesiones inactivas a la ruta de modelo seleccionada. Revisa las propuestas en la biblioteca de recuerdos.';

  @override
  String get distillationEnabled => 'Activada';

  @override
  String get distillationLookback => 'Días de historial';

  @override
  String get allSessions => 'Todas las sesiones de la lista';

  @override
  String get distillationRun => 'Leer ahora';

  @override
  String distillationStarted(String date, String time) {
    return 'Último inicio el $date a las $time';
  }

  @override
  String distillationSummary(String attempted, String read, String proposed) {
    return 'Intentos $attempted · Sesiones leídas $read · Nuevas propuestas $proposed';
  }

  @override
  String get reviewMemoryCandidates => 'Revisar recuerdos propuestos';

  @override
  String get pluginBundles => 'Biblioteca compartida de complementos';

  @override
  String get piProjectPackages => 'Paquetes de proyecto de Pi';

  @override
  String get claudeProjectPackages => 'Plugins de proyecto de Claude Code';

  @override
  String get codexProjectPackages => 'Plugins de proyecto de Codex';

  @override
  String get antigravityProjectPackages => 'Plugins de proyecto de Antigravity';

  @override
  String get workspacePluginConfirm =>
      'El cliente puede ejecutar código del plugin revisado al abrir este proyecto de confianza.';

  @override
  String get claudePackageConfirm =>
      'Claude Code instalará el plugin revisado para este proyecto. Al abrir el proyecto, Claude Code puede ejecutar los hooks del plugin.';

  @override
  String get piPackageConfirm =>
      'Pi puede ejecutar extensiones de paquetes al abrir un proyecto de confianza.';

  @override
  String get piExportAssignments => 'Exportar asignaciones';

  @override
  String get piApplyAssignments => 'Aplicar asignaciones';

  @override
  String get piAssignmentsTooLarge =>
      'El archivo de asignaciones supera 1 MiB.';

  @override
  String piPackageStatus(String status) {
    String _temp0 = intl.Intl.selectLogic(status, {
      'available': 'Disponible para asignar',
      'applied': 'Asignado',
      'pending': 'Listo para sincronizar',
      'detached': 'Paquete retirado de la biblioteca',
      'conflict': 'Se conservó la entrada existente',
      'other': '',
    });
    return '$_temp0';
  }

  @override
  String get importPluginBundle => 'Importar paquete de complementos';

  @override
  String get previewPluginBundle => 'Vista previa del paquete';

  @override
  String get pluginBundleSource => 'Carpeta, manifiesto o URL de Git';

  @override
  String get noPluginBundles => 'No hay paquetes de complementos guardados.';

  @override
  String get otherPluginEntries => 'Otras entradas del manifiesto';

  @override
  String get noBundleResources => 'Este archivo no contiene recursos.';

  @override
  String get copyBundleResource => 'Copiar a la biblioteca';

  @override
  String get bundleResourceCopied => 'Copiado a la biblioteca';

  @override
  String get openPluginArchive => 'Abrir archivo TAR';

  @override
  String get exportPluginArchive => 'Exportar archivo del complemento';

  @override
  String get pluginArchiveSaved => 'Archivo del complemento guardado';

  @override
  String get pluginCatalog => 'Explorar complementos';

  @override
  String get noAvailablePlugins =>
      'No hay complementos disponibles en estos mercados.';

  @override
  String get exportPluginSettings => 'Exportar ajustes de complementos';

  @override
  String get importPluginSettings => 'Importar ajustes de complementos';

  @override
  String get claudePlugins => 'Complementos de Claude Code';

  @override
  String get pluginMarketplaces => 'Mercados de complementos';

  @override
  String get addPluginMarketplace => 'Añadir mercado';

  @override
  String get pluginSource => 'Ruta o URL del mercado';

  @override
  String get installPlugin => 'Instalar complemento';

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
  String get updatePlugin => 'Actualizar complemento';

  @override
  String get enablePlugin => 'Activar complemento';

  @override
  String get disablePlugin => 'Desactivar complemento';

  @override
  String get pluginEnabled => 'Activado';

  @override
  String get noClaudePlugins =>
      'No hay complementos de Claude Code instalados en este ámbito.';

  @override
  String get shareGroup => 'Copiar grupo para compartir';

  @override
  String get groupCopied => 'Grupo copiado al portapapeles';

  @override
  String get importGroup => 'Importar grupo';

  @override
  String get sharedGroupText => 'Texto del grupo compartido';

  @override
  String get replaceGroup => 'Reemplazar el grupo existente con el mismo ID';

  @override
  String get missingMembers => 'Miembros no disponibles';

  @override
  String get replacedMembers => 'Miembros sustituidos';

  @override
  String routeSession(String id) {
    return 'Sesión $id';
  }

  @override
  String get enableGroup => 'Activar grupo';

  @override
  String get disableGroup => 'Desactivar grupo';

  @override
  String get listGroupModels =>
      'Mostrar los modelos del grupo en los catálogos de los clientes';

  @override
  String get copyGroup => 'Duplicar grupo';

  @override
  String get groupNote => 'Nota del grupo (opcional)';

  @override
  String get firstContentSeconds =>
      'Límite de espera del primer contenido (segundos)';

  @override
  String get groupFirstContentHelp =>
      'Usa 0 para heredar el valor o -1 para esperar al miembro.';

  @override
  String get defaultFirstContentHelp =>
      'Valor predeterminado para los grupos. Usa 0 o -1 para esperar a cada miembro.';

  @override
  String get invalidFirstContent =>
      'Introduce un número entero entre -1 y 2147483647.';

  @override
  String get groupPatienceSeconds => 'Plazo de reintentos (segundos)';

  @override
  String get groupPatienceHelp =>
      'Usa 0 para heredar el plazo o -1 para desactivar los reintentos.';

  @override
  String get groupRoutingRules => 'Reglas de enrutamiento (JSON)';

  @override
  String get invalidGroupRoutingRules =>
      'Introduce un array JSON de reglas o un objeto JSON con un array rules.';

  @override
  String get classifyTimeoutSeconds =>
      'Tiempo límite del clasificador (segundos)';

  @override
  String get classifyTimeoutHelp =>
      'Usa de 1 a 60 segundos o 0 para el valor predeterminado de 15 segundos.';

  @override
  String get defaultGroupPatienceHelp =>
      'Usa 0 para 60 segundos o -1 para desactivar los reintentos.';

  @override
  String get invalidGroupPatience =>
      'Introduce un número entero entre -1 y 240.';

  @override
  String get enableMember => 'Activar miembro';

  @override
  String get disableMember => 'Desactivar miembro';

  @override
  String get manualRouting => 'Selección manual';

  @override
  String get selectMember => 'Seleccionar este miembro';

  @override
  String get providerCatalogs =>
      'Identificadores de catálogo de models.dev (opcional)';

  @override
  String get anthropicAuthHeader => 'Cabecera de la clave de API de Anthropic';

  @override
  String get deepseekNativeFetch =>
      'Permitir que DeepSeek Flash abra páginas durante las búsquedas web';

  @override
  String get providerSearches =>
      'Este proveedor admite búsquedas web en Messages o Responses';

  @override
  String get automaticAuthHeader => 'Automática';

  @override
  String get autoGroups =>
      'Agrupar modelos equivalentes de distintos proveedores';

  @override
  String get restoreGroup => 'Restaurar grupo';

  @override
  String get vertexProject => 'Configuración del proyecto de Vertex AI';

  @override
  String get cloudProjectId => 'ID del proyecto de Google Cloud';

  @override
  String get vertexLocation => 'Ubicación de Vertex AI';

  @override
  String get googleCredentials => 'Archivo ADC (opcional)';

  @override
  String get impersonateAccount =>
      'Cuenta de servicio que se va a suplantar (opcional)';

  @override
  String get models => 'Modelos';

  @override
  String get modelCopied => 'ID del modelo copiado';

  @override
  String get noModelsFound => 'No hay modelos coincidentes';

  @override
  String get routingStrategy => 'Estrategia de enrutamiento';

  @override
  String get listedOrder => 'Orden de la lista';

  @override
  String get weightedOrder => 'Rotación ponderada';

  @override
  String get quotaSoonest => 'Próximo reinicio de cuota';

  @override
  String get quotaLeastUsed => 'Menor uso primero';

  @override
  String get quotaPace => 'Cuota semanal restante por hora';

  @override
  String get quotaPaceDrain =>
      'Agotar la cuota próxima a vencer cuenta por cuenta';

  @override
  String get routeReceiving => 'Recibiendo respuesta';

  @override
  String get routeFirstToken => 'Primer token';

  @override
  String get routeQueued => 'Tiempo en cola';

  @override
  String get routeTierAsked => 'Nivel solicitado';

  @override
  String get routeTierSent => 'Nivel enviado';

  @override
  String get sentModel => 'Modelo enviado al proveedor';

  @override
  String get listedModelId => 'ID de modelo en el catálogo';

  @override
  String get modelApi => 'API del proveedor';

  @override
  String get modelSpeed => 'Nivel de servicio';

  @override
  String get inheritTier => 'Heredar nivel de servicio';

  @override
  String get offerFast => 'Ofrecer Fast a los clientes';

  @override
  String get offerFastHelp =>
      'Para proveedores que admiten Fast pero no lo indican en el catálogo. Se conserva el nivel predeterminado.';

  @override
  String get clientSpeeds => 'Nivel por cliente';

  @override
  String get memberSpeeds => 'Nivel por miembro';

  @override
  String get tierUnavailable => 'No disponible con esta API';

  @override
  String get listedModelIdHelp =>
      'Los clientes y grupos de enrutamiento usan este ID. Bórralo para restaurar el ID original del proveedor.';

  @override
  String get sentModelHelp =>
      'Usa * para el ID del modelo del catálogo. Deja el campo vacío para heredar el valor predeterminado. Se aplica a Chat, Responses y Messages, incluido el recuento de tokens.';

  @override
  String get usageCredits => 'Créditos consumidos';

  @override
  String get usageWebSearches => 'Búsquedas web';

  @override
  String get usagePageReads => 'Páginas leídas';

  @override
  String get creditRate => 'Créditos por solicitud';

  @override
  String get routeTierServed => 'Nivel informado';

  @override
  String get routeUpstreamStop => 'Motivo de finalización del proveedor';

  @override
  String get routeCheap => 'Precio configurado más bajo';

  @override
  String get keyRoutingFollow => 'Usar la estrategia del grupo';

  @override
  String get quotaDrain => 'Agotar la cuota de cada cuenta en orden';

  @override
  String get routeFree => 'Modelos gratuitos y luego orden de la lista';

  @override
  String get routeExpiring =>
      'Cuota gratuita por vencer y luego próxima renovación';

  @override
  String get routeFreeCheap => 'Cuota gratuita por vencer y luego menor precio';

  @override
  String get routeSmall => 'Menor contexto suficiente';

  @override
  String get routeFast => 'Transmisiones recientes más rápidas';

  @override
  String get accountFirst => 'Mover al principio de la lista de cuentas';

  @override
  String get accountCap => 'Uso máximo de cuota';

  @override
  String get accountExcluded => 'ID de modelos excluidos, uno por línea';

  @override
  String get accountPool => 'Ajustes para todas las cuentas del complemento';

  @override
  String get accountAffinity => 'Afinidad de sesión';

  @override
  String get accountPrefer => 'Preferir la última cuenta';

  @override
  String get accountSession => 'Distribuir sesiones nuevas';

  @override
  String get accountStrict => 'Usar la misma cuenta o devolver un error';

  @override
  String get reportedTokens => 'Tokens registrados';

  @override
  String get modelProfiles => 'Perfiles de modelos de clientes';

  @override
  String get modelProfileName => 'Nombre del perfil';

  @override
  String get modelProfileHelp =>
      'Elija una lista por cliente. El primer modelo será el predeterminado si se admite. Al aplicar el perfil se actualizarán los archivos de configuración de los clientes elegidos.';

  @override
  String get applyModelProfile => 'Aplicar perfil';

  @override
  String get tokenInput => 'Entrada';

  @override
  String get tokenOutput => 'Salida';

  @override
  String get tokenCache => 'Lectura / escritura en caché';

  @override
  String get tokenRates => 'USD por millón de tokens';

  @override
  String get modelLimits => 'Configuración del modelo';

  @override
  String get contextWindow => 'Ventana de contexto';

  @override
  String get outputLimit => 'Máximo de tokens de salida';

  @override
  String get limitHelp =>
      'Introduce una cantidad como 128k o 1m. Deja el campo vacío para heredar el valor predeterminado.';

  @override
  String get invalidLimit => 'Introduce entre 1 y 4.294.967.295 tokens.';

  @override
  String get usageAlias => 'Alias de uso';

  @override
  String get usageAliasHelp =>
      'Agrupa el uso bajo este ID de modelo en cada proveedor. Cada solicitud conserva su tarifa. Vacía el campo para quitar el alias.';

  @override
  String get largestWindow => 'Mayor ventana de los miembros';

  @override
  String get smallestWindow => 'Menor ventana de los miembros';

  @override
  String get fixedWindow => 'Ventana personalizada';

  @override
  String get compactAt => 'Compactar al llegar a (tokens)';

  @override
  String get longConversations => 'Conversaciones largas';

  @override
  String get compactHelp =>
      'Los umbrales de modelos, proveedores y grupos tienen prioridad. Con la política automática compartida, Grok Build usa su propio valor predeterminado. Vuelve a aplicar los perfiles para actualizar los archivos.';

  @override
  String get compactPolicy => 'Política de compactación';

  @override
  String get sharedPolicy => 'Política común';

  @override
  String get compactPercent => 'Ventana usada antes de compactar (%)';

  @override
  String get percentRange => 'Introduce un entero del 1 al 100.';

  @override
  String get defaultWindow => 'Ventana predeterminada del catálogo';

  @override
  String get fullWindow => 'Ventana máxima disponible';

  @override
  String get clientWindows => 'Ventanas de contexto por cliente';

  @override
  String get clientWindowsHelp =>
      'Configura la ventana que ve cada cliente. Deja el campo vacío para heredar el valor predeterminado. Vuelve a aplicar los perfiles para actualizar los archivos.';

  @override
  String get catalogRates => 'Precios del catálogo';

  @override
  String get otelExport => 'Exportación OTLP';

  @override
  String get gatewayKeys => 'Claves de la puerta de enlace';

  @override
  String get keyAdd => 'Añadir clave';

  @override
  String get keyGroups => 'Grupos de cuentas';

  @override
  String get keyGroupExport => 'Exportar copia cifrada';

  @override
  String get keyGroupImport => 'Importar copia cifrada';

  @override
  String get keyGroupSync => 'Sincronizar grupos de cuentas';

  @override
  String get keyGroupLocal => 'Cambios en este dispositivo';

  @override
  String get keyGroupRemote => 'Cambios en el almacenamiento remoto';

  @override
  String get keyGroupUnchanged => 'Sin cambios';

  @override
  String routeServedModel(String model) {
    return 'Modelo indicado $model';
  }

  @override
  String get keyAddGroup => 'Añadir grupo de cuentas';

  @override
  String get keyShareQuotas => 'Permitir consultas locales de cuota';

  @override
  String get keyShareMemory =>
      'Permitir leer y escribir en la memoria compartida mediante MCP';

  @override
  String get keyChatOnly => 'Mostrar solo modelos de chat';

  @override
  String get shareLan => 'Compartir en la red local';

  @override
  String get keyAdmin => 'Administración de la puerta de enlace';

  @override
  String get keyAdminLocal => 'Solo este equipo';

  @override
  String get keyAdminAny => 'Este equipo y la red compartida';

  @override
  String get keyAdminHelp =>
      'Los administradores pueden emitir claves, cambiar presupuestos y editar grupos de enrutamiento y cuentas.';

  @override
  String get keyReadOnly => 'Solo lectura';

  @override
  String get keyReadOnlyHelp =>
      'Solo permite consultar el uso, los límites, las cuotas y la actividad autorizada. Al activarlo se retiran los permisos de administración y emisión de claves.';

  @override
  String get keyFollow => 'Usar los ajustes de la puerta de enlace';

  @override
  String get keyServiceTier => 'Nivel de servicio de OpenAI';

  @override
  String get keyTierFollow => 'Usar el nivel solicitado';

  @override
  String get keyTierStandard => 'Estándar';

  @override
  String get keyAliases => 'Alias de modelos';

  @override
  String get keyAliasesHelp =>
      'Asigna un nombre a un modelo o grupo para esta clave. Los permisos y presupuestos siguen aplicándose al destino original.';

  @override
  String get keyAliasAdd => 'Seleccionar un modelo o grupo';

  @override
  String get keyAliasName => 'Nombre que ve el cliente';

  @override
  String get keyAliasInvalid =>
      'Elige un destino permitido y un nombre único de hasta 120 bytes sin espacios ni patrones.';

  @override
  String get keyConcurrency => 'Solicitudes simultáneas';

  @override
  String get providerLimits => 'Límites de solicitudes';

  @override
  String get providerLimitsHelp =>
      'Los límites de cada cuenta o clave de API se comparten entre todos sus modelos. Los campos vacíos usan los valores predeterminados del complemento, si existen. Escribe 0 para quitar un límite.';

  @override
  String get providerRpm => 'Solicitudes por minuto';

  @override
  String get providerActiveAccounts => 'Cuentas simultáneas';

  @override
  String get providerQueueSize => 'Solicitudes en cola';

  @override
  String get providerQueueWait => 'Espera máxima (s)';

  @override
  String get providerOverridesHelp =>
      'Solicitudes simultáneas por cuenta o clave. Deja el campo vacío para usar el límite del proveedor o escribe 0 para quitarlo.';

  @override
  String get keyConcurrencyHelp =>
      'Introduce de 1 a 1000 o deja el campo vacío para no limitarlo. Las solicitudes adicionales esperan en orden hasta que termine una respuesta.';

  @override
  String get keySessions => 'Conversaciones activas';

  @override
  String get keySessionsHelp =>
      'Introduce de 1 a 1000 o deja el campo vacío para no limitarlo. Al alcanzar el límite, las conversaciones existentes pueden continuar. Tras 30 minutos de inactividad se libera la plaza.';

  @override
  String get keyTemporary => 'Clave temporal';

  @override
  String get keyMinutes => 'Duración en minutos (1–43 200)';

  @override
  String get keyExpiry => 'Caduca';

  @override
  String get keyParent => 'Clave emisora';

  @override
  String get keyIssuer => 'Permitir la emisión de claves temporales';

  @override
  String get keyIssuerHelp =>
      'Las claves temporales heredan los permisos y comparten el presupuesto de la clave emisora. Los límites adicionales se aplican a cada clave por separado.';

  @override
  String get shareLanHelp =>
      'Escuchar por HTTP en todas las interfaces. Los clientes remotos necesitan una clave de puerta de enlace con nombre.';

  @override
  String get allowedIps =>
      'IP o rangos CIDR permitidos, uno por línea (vacío permite todos)';

  @override
  String get keyExclude => 'Excluir la siguiente selección';

  @override
  String get keyNoModels => 'Bloquear todos los modelos';

  @override
  String get keyNoMcp => 'Bloquear todos los servidores MCP';

  @override
  String get mcpRouterHelp =>
      'Los clientes autenticados pueden usar herramientas y ejecutar comandos locales. Limita el acceso por clave. Al guardar se actualizan los proyectos compatibles. El enrutamiento requiere un puerto fijo.';

  @override
  String get keyLimits => 'Límites de uso';

  @override
  String get keyResetLimit => 'Restablecer uso';

  @override
  String get keyAddLimit => 'Añadir límite';

  @override
  String keyReserved(String amount) {
    return 'Reserva de $amount';
  }

  @override
  String get keyAccountWindow => 'Periodo de cuota de la cuenta';

  @override
  String get keyCustom => 'Clave existente del cliente (opcional)';

  @override
  String get keyCustomHelp =>
      'Deja el campo vacío para generar una clave. Usa entre 8 y 256 caracteres ASCII imprimibles sin espacios ni el prefijo sk-forge-.';

  @override
  String get keyCountCache => 'Contar lecturas de caché';

  @override
  String get keyPeriodHelp =>
      'Elige un periodo o indica horas (5h) o días (10d). Limita los tokens, el coste o ambos. Se aplican todos los límites activos.';

  @override
  String get keyRename => 'Cambiar nombre';

  @override
  String get rotateKey => 'Rotar clave';

  @override
  String get rotateKeyHelp =>
      'La clave actual dejará de servir para nuevas solicitudes.';

  @override
  String get keyAccounts => 'Cuentas permitidas';

  @override
  String get keyAll => 'Sin restricciones';

  @override
  String get keyOnce => 'Copia la clave ahora. Solo se muestra una vez.';

  @override
  String get keyScopeHelp =>
      'Una lista vacía permite todo. Un grupo autoriza el acceso a través del grupo. Los límites de cuenta también se aplican a rutas alternativas.';

  @override
  String get otelHelp =>
      'Envía al colector la duración, los ID de modelo y proveedor, el tipo de cliente, el estado, los tokens y el coste estimado. Los mensajes, las respuestas, los ID de sesión y los nombres de cuenta se quedan en el equipo.';

  @override
  String get otelEndpoint => 'URL base del colector';

  @override
  String get otelInvalid =>
      'Usa una URL HTTP o HTTPS sin credenciales, consulta ni fragmento.';

  @override
  String get otelMetrics => 'Exportar histogramas de latencia y tokens';

  @override
  String get otelFailures => 'Exportaciones OTLP incompletas';

  @override
  String get cacheReadPrice => 'Lectura de caché';

  @override
  String get cacheWritePrice => 'Escritura en caché';

  @override
  String get cacheWriteHour => 'Escritura en caché (1 hora)';

  @override
  String get contextRate => 'Precio de contexto largo';

  @override
  String get contextAbove => 'Más tokens de entrada que';

  @override
  String get invalidPriceThreshold =>
      'Introduce un entero positivo que no se use en otro nivel.';

  @override
  String get priceStart => 'Inicio';

  @override
  String get priceEnd => 'Fin';

  @override
  String get priceMultiplier => 'Multiplicador de precio';

  @override
  String get priceWindow => 'Franja tarifaria (UTC)';

  @override
  String get priceWindowHelp =>
      'La primera franja aplicable multiplica la tarifa del proveedor. Si se omiten días o modelos, se incluyen todos. Las franjas nocturnas se asignan al día de inicio.';

  @override
  String get tokenReasoning => 'Razonamiento';

  @override
  String get estimatedCost => 'Coste estimado';

  @override
  String get usageBreakdown => 'Desglose del uso';

  @override
  String get bySession => 'Por sesión';

  @override
  String get byAccount => 'Por proveedor y cuenta';

  @override
  String get byModel => 'Por modelo';

  @override
  String get contextUsed => 'Contexto utilizado';

  @override
  String get affinityDefault => 'Usar los ajustes del proveedor';

  @override
  String get affinityTurn => 'Mantener la ruta durante un turno';

  @override
  String get affinityStrict => 'Mantener la ruta o devolver un error';

  @override
  String get usageHistory => 'Historial de uso local';

  @override
  String get usageHistoryHelp =>
      'Guarda metadatos y recuentos de tokens durante 30 días. Solo se guarda el hash del ID de sesión.';

  @override
  String usageDays(int days) {
    return 'Últimos $days días';
  }

  @override
  String usageCounts(int requests, int retried, int failed, int cancelled) {
    return '$requests solicitudes · $retried recuperadas tras reintentar · $failed fallidas · $cancelled canceladas';
  }

  @override
  String get usageIncomplete => 'Registros ausentes o ilegibles';

  @override
  String get usageOther => 'Otras entradas';

  @override
  String routeBodyError(String kind) {
    String _temp0 = intl.Intl.selectLogic(kind, {
      'cancelled': 'Respuesta cancelada',
      'incomplete': 'Respuesta incompleta',
      'other': 'Error en la respuesta',
    });
    return '$_temp0';
  }

  @override
  String get byProviderKey => 'Por clave del proveedor';

  @override
  String get byDay => 'Por día';

  @override
  String get restoreRedactions =>
      'Restaurar valores ocultos en respuestas y argumentos de herramientas';

  @override
  String get memberWeight => 'Peso del miembro';

  @override
  String get invalidWeight => 'Introduce un entero entre 1 y 1000.';

  @override
  String get providers => 'Proveedores';

  @override
  String get routes => 'Rutas';

  @override
  String get groups => 'Grupos de rutas';

  @override
  String get gateway => 'Puerta de enlace';

  @override
  String get language => 'Idioma';

  @override
  String get systemLanguage => 'Idioma del sistema';

  @override
  String confirmRemove(String value) {
    return '¿Quitar $value?';
  }

  @override
  String get cancel => 'Cancelar';

  @override
  String get remove => 'Quitar';

  @override
  String get save => 'Guardar';

  @override
  String get webLogin => 'Acceso web';

  @override
  String get antigravityPlugin => 'Antigravity plugin';

  @override
  String get webSignOut => 'Cerrar sesión';

  @override
  String get webSwitchAccount => 'Cambiar de cuenta';

  @override
  String get loginHelp => 'Inicia sesión en Chrome y verifica el acceso aquí.';

  @override
  String get doubaoLoginHelp =>
      'Inicia sesión en Doubao desde Chrome y verifica el acceso aquí. Chrome quedará en segundo plano con la sesión abierta.';

  @override
  String get doubaoLoginVerified =>
      'Inicio de sesión en Doubao verificado. La sesión de Chrome sigue abierta en segundo plano.';

  @override
  String get closeLogin => 'Verificar inicio de sesión';

  @override
  String get webLoginVerified => 'Inicio de sesión web verificado';

  @override
  String webLoginCatalogWarning(String reason) {
    return 'Inicio de sesión verificado. No se pudieron actualizar los modelos: $reason';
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
  String get duplicateGroup => 'Este ID de grupo ya existe.';

  @override
  String get addProvider => 'Añadir proveedor';

  @override
  String get newGroup => 'Nuevo grupo';

  @override
  String get routingTemplates => 'Plantillas de enrutamiento';

  @override
  String get templateHelp =>
      'El grupo sigue los cambios del catálogo hasta que edites los miembros, la estrategia, las reglas o el clasificador.';

  @override
  String get templateName => 'Nombre del grupo (opcional)';

  @override
  String get templateClassifier => 'Clasificador';

  @override
  String get templateSmart => 'Elegir según la complejidad de la tarea';

  @override
  String get templateThrifty =>
      'Priorizar el bajo coste y cambiar si se requiere más razonamiento';

  @override
  String get templateSteady => 'Cambiar de proveedor si falla el actual';

  @override
  String get templatePlan => 'Priorizar suscripciones y planes de tokens';

  @override
  String get templateFast => 'Probar primero el proveedor más rápido';

  @override
  String get templateEven => 'Alternar proveedores del mismo modelo';

  @override
  String get templateNeedsProviders =>
      'Añade modelos de chat de al menos dos proveedores.';

  @override
  String get templateNeedsCheap => 'Añade un modelo de chat más económico.';

  @override
  String get templateNeedsPlan => 'Añade una suscripción o un plan de tokens.';

  @override
  String get templateNeedsClassifier =>
      'Añade un modelo que admita la clasificación.';

  @override
  String get stopToEdit =>
      'Detén la puerta de enlace para editar su configuración.';

  @override
  String get reload => 'Volver a cargar';

  @override
  String get reloadConfig => 'Recargar configuración';

  @override
  String providerCount(int count) {
    return 'Proveedores: $count';
  }

  @override
  String presetCount(int count) {
    return 'Elige entre $count ajustes de API o introduce una URL base.';
  }

  @override
  String get providerHelp =>
      'Añade una URL de origen y un ID de modelo para admitir solicitudes.';

  @override
  String get removeProvider => 'Quitar proveedor';

  @override
  String get webProviders => 'Proxy del navegador';

  @override
  String get webHelp =>
      'Instala Chrome y una versión compatible de ChromeDriver. Añade un sitio, verifica el inicio de sesión y copia la URL base y la clave desde la pasarela.';

  @override
  String get webPendingAuthorization =>
      'La integración de las versiones web de Doubao, Qwen y Tencent Yuanbao requiere autorización de sus proveedores.';

  @override
  String get doubaoBrand => 'Doubao';

  @override
  String get qwenBrand => 'Qwen';

  @override
  String get yuanbaoBrand => 'Tencent Yuanbao';

  @override
  String openOfficialWebSite(String site) {
    return 'Abrir el sitio de $site';
  }

  @override
  String get webApiBase => 'URL base del proxy del navegador';

  @override
  String get copyWebApiBase => 'Copiar la URL base del proxy del navegador';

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
    return '$value web';
  }

  @override
  String get groupNeedsProvider =>
      'Añade un proveedor y un modelo antes de crear un grupo de rutas.';

  @override
  String get groupHelp =>
      'Añade miembros por prioridad. Si hay límites de uso o fallos del servidor, se prueba el siguiente.';

  @override
  String get removeGroup => 'Quitar grupo';

  @override
  String recentAttempts(int count) {
    return 'Intentos recientes de conexión: $count';
  }

  @override
  String get historyLimit => 'Proceso actual · últimos 128 intentos';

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
  String get waiting => 'Esperando una solicitud del cliente.';

  @override
  String get historyHelp => 'Inicia la puerta de enlace para ver el historial.';

  @override
  String get running => 'Puerta de enlace activa';

  @override
  String get stopped => 'Puerta de enlace detenida';

  @override
  String get stop => 'Detener puerta de enlace';

  @override
  String get start => 'Iniciar puerta de enlace';

  @override
  String get keyCopied => 'Clave copiada';

  @override
  String get copyKey => 'Copiar clave de cliente';

  @override
  String get networkSettings => 'Configuración de red';

  @override
  String get browserOrigins =>
      'Orígenes de navegador permitidos (uno por línea)';

  @override
  String get localPeer => 'ID del par local';

  @override
  String get copyPeer => 'Copiar ID del par';

  @override
  String get peerCopied => 'ID del par copiado';

  @override
  String get listenAddress => 'Dirección de escucha';

  @override
  String get disabled => 'Desactivado';

  @override
  String get trustedPeers => 'Pares de confianza';

  @override
  String get clients => 'Conexiones de clientes';

  @override
  String get clientPicker => 'Cliente';

  @override
  String get clientAddressPending =>
      'Inicia la puerta de enlace para obtener la dirección de este cliente.';

  @override
  String get clientSettings => 'Ajustes del cliente';

  @override
  String get clientResources => 'Recursos locales';

  @override
  String get supportedClients => 'Perfiles de cliente';

  @override
  String get noProviderModels => 'No hay modelos configurados';

  @override
  String get noMatchingAttempts =>
      'Ninguna solicitud coincide con la búsqueda.';

  @override
  String get agentRoot => 'URL raíz de la API del agente';

  @override
  String get copyRoot => 'Copiar URL raíz';

  @override
  String get rootCopied => 'URL raíz copiada';

  @override
  String get agentHelp =>
      'Añade /v1 para clientes Chat Completions y Responses. El historial muestra el agente seleccionado.';

  @override
  String get tunnel => 'Túnel a la puerta de enlace remota';

  @override
  String get disconnected => 'Desconectado';

  @override
  String get connect => 'Conectar';

  @override
  String get disconnect => 'Desconectar';

  @override
  String get apiBase => 'URL base de la API';

  @override
  String get copyBase => 'Copiar URL base';

  @override
  String get baseCopied => 'URL base de la API copiada';

  @override
  String get changed => 'Cambió la configuración. Vuelve a cargar los modelos.';

  @override
  String get catalogRefreshInterval =>
      'Intervalo de actualización del catálogo de modelos';

  @override
  String get catalogAutoInclude =>
      'Incluir automáticamente los modelos que coincidan con estas reglas';

  @override
  String modelsRead(int count) {
    return 'Modelos encontrados: $count. Puedes editar la lista antes de guardarla.';
  }

  @override
  String get presetLoaded =>
      'Modelos predefinidos cargados. Ajusta la lista a tu cuenta.';

  @override
  String get editProvider => 'Editar proveedor';

  @override
  String get searchPresets => 'Buscar ajustes por nombre';

  @override
  String get providerId => 'ID del proveedor';

  @override
  String get renameProvider => 'Cambiar el nombre del proveedor';

  @override
  String get keyEnv => 'Variable de entorno de la clave API';

  @override
  String get keyHint => 'Opcional para servicios locales o Bedrock con AWS IAM';

  @override
  String get resourceRoot => 'URL raíz del recurso';

  @override
  String get modelIds => 'ID de modelos de origen, uno por línea';

  @override
  String get providerFallback =>
      'Modelos o grupos de respaldo, en orden, uno por línea';

  @override
  String get allowProviderFallback =>
      'Aceptar solicitudes de respaldo de otros proveedores';

  @override
  String protocolBase(String value) {
    return 'URL base de $value';
  }

  @override
  String get catalogUrl => 'URL del catálogo de modelos (opcional)';

  @override
  String get catalogHint =>
      'Deja en blanco para usar el catálogo predeterminado';

  @override
  String get readingModels => 'Cargando modelos';

  @override
  String get readModels => 'Cargar catálogo de modelos';

  @override
  String get requiredField => 'Este campo es obligatorio.';

  @override
  String get createGroup => 'Crear grupo de rutas';

  @override
  String get editGroup => 'Editar grupo de rutas';

  @override
  String get groupId => 'ID del grupo de rutas';

  @override
  String get raisePriority => 'Aumentar prioridad';

  @override
  String get removeMember => 'Quitar miembro';

  @override
  String get addCandidate => 'Añadir modelo candidato';

  @override
  String get connectRemote => 'Conectar a una puerta de enlace remota';

  @override
  String get remoteQuic => 'Dirección QUIC remota (con /p2p/PeerID)';

  @override
  String get localTunnel => 'Dirección de escucha local del túnel';

  @override
  String get tunnelHelp =>
      'Autoriza este ID de par en la puerta remota. Los clientes del túnel local usan la clave remota.';

  @override
  String get loopback => 'Dirección de bucle local HTTP';

  @override
  String get peerListen => 'Dirección de escucha P2P (vacía para desactivar)';

  @override
  String get allowedPeers => 'ID de pares permitidos, uno por línea';

  @override
  String get rotateMembers => 'Alternar el primer miembro';
}
