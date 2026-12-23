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
  String get registerSubscriptionPlugin =>
      'Registrar complemento de suscripción';

  @override
  String get connectCopilot => 'Conectar GitHub Copilot';

  @override
  String get copilotAdapterFile =>
      'Seleccionar el adaptador de Crabforge para Copilot';

  @override
  String get copilotRuntimeFile =>
      'Seleccionar el ejecutable oficial de Copilot';

  @override
  String get subscriptionPluginTrust =>
      'Registra solo ejecutables locales de confianza.';

  @override
  String get subscriptionPluginBrowser =>
      'Completa el inicio de sesión en el navegador.';

  @override
  String get subscriptionQuotaUnknown => 'Cuota restante no disponible';

  @override
  String get subscriptionAccountUnavailable =>
      'Estado de la cuenta no disponible';

  @override
  String get providerAdvanced => 'Ajustes avanzados';

  @override
  String get providerProtocol => 'Protocolo de API';

  @override
  String get providerApiKey => 'Clave de API (opcional)';

  @override
  String get invalidProviderApiKey =>
      'Introduce hasta 4096 caracteres ASCII imprimibles sin espacios.';

  @override
  String get customProvider => 'Proveedor personalizado';

  @override
  String get providerApiKeyHelp =>
      'Se guarda en la carpeta de datos local de Crabforge. Deja el campo vacío para conservar la clave actual.';

  @override
  String get quickClientSetup => 'Configuración rápida de clientes';

  @override
  String get quickClientSetupHelp =>
      'Elige un cliente detectado para ver un proveedor recomendado y conectarlo a esta puerta de enlace.';

  @override
  String get clientCliReady => 'CLI detectada';

  @override
  String get clientAppReady => 'Aplicación de escritorio detectada';

  @override
  String get clientProfileFound => 'Perfil local encontrado';

  @override
  String get clientNotDetected => 'CLI no detectada';

  @override
  String get clientInstallGuide => 'Guía de instalación';

  @override
  String configureProvider(String name) {
    return 'Configurar $name';
  }

  @override
  String get copyLaunchCommand => 'Copiar comando de inicio';

  @override
  String get clientLaunchHelp =>
      'Inicia la puerta de enlace y ejecuta el comando copiado en tu proyecto.';

  @override
  String get clientFixedPort =>
      'Configura un puerto de escucha fijo en Puerta de enlace para configurar clientes o copiar comandos de inicio.';

  @override
  String get configureClient => 'Guardar configuración del cliente';

  @override
  String get configureClientHelp =>
      'Añade la dirección de la puerta de enlace y el catálogo de modelos a la configuración del cliente. Usa la ubicación predeterminada o elige un archivo existente.';

  @override
  String get chooseClientConfig => 'Elegir archivo';

  @override
  String get openCodeConfigured =>
      'En OpenCode, ejecuta /reload. Usa /connect para introducir la clave de la puerta de enlace y /models para seleccionar un modelo de Crabforge.';

  @override
  String get harnessConfigured =>
      'Guarda la clave de la puerta de enlace en CRABFORGE_API_KEY para settings.yaml o en CRABFORGE_GATEWAY_KEY para un parche de Cordis. Vuelve a abrir DeepSeek Harness.';

  @override
  String get shellClientConfigured =>
      'Ejecuta el comando copiado en tu terminal para abrir esta configuración con la clave de la puerta de enlace.';

  @override
  String get clientCommandCopied => 'Comando de inicio copiado';

  @override
  String get clientConnectionSettings => 'Ajustes de conexión';

  @override
  String get harnessSetupHelp =>
      'En DeepSeek Harness, abre Ajustes → Modelos y añade un proveedor personalizado. Usa el ID del proveedor, la URL base, el protocolo y el ID del modelo que aparecen abajo. Pega la clave de cliente de Crabforge.';

  @override
  String get workBuddySetupHelp =>
      'En WorkBuddy, abre Ajustes → Modelos → Añadir modelo y elige Personalizado. Activa Protocolo personalizado en Ajustes avanzados. Pega el punto de conexión, el ID exacto del modelo y la clave de cliente de Crabforge. Activa las llamadas a herramientas para tareas del agente.';

  @override
  String get harnessGatewayHelp =>
      'Inicia la puerta de enlace para copiar la clave de cliente.';

  @override
  String get accountUsage => 'Cuentas y saldos';

  @override
  String get agyUsageHelp =>
      'Después de iniciar sesión en Antigravity CLI, usa /usage para consultar las cuotas de los modelos y cuándo se restablecen, o /credits para ver tu saldo de créditos de IA.';

  @override
  String get agyOpenCli => 'Abrir Antigravity CLI';

  @override
  String get agyManualSignIn => 'Iniciar sesión con un código de autorización';

  @override
  String get agyAuthorizationHelp =>
      'Si la CLI no puede abrir un navegador, abre la dirección de Google que muestra e introduce el código de autorización en la CLI. Google determina qué cuentas y regiones admiten el inicio de sesión.';

  @override
  String get agySignInRequired =>
      'Abre Antigravity CLI e inicia sesión. Después, actualiza el uso aquí.';

  @override
  String get agyLaunchFailed =>
      'No se pudo abrir Antigravity CLI. Comprueba el terminal y la configuración de Antigravity.';

  @override
  String get agySharedGateway =>
      'Antigravity CLI usa la pasarela de la aplicación de escritorio. Para usar tu cuenta de Google, desactiva esa pasarela o contacta con el administrador. Puedes seguir iniciando un modelo de Crabforge directamente.';

  @override
  String get usageRefresh => 'Actualizar consumo';

  @override
  String get usageApiBlocked =>
      'El proveedor indicó que el saldo es insuficiente para las solicitudes de API.';

  @override
  String get usageApiBalance => 'Saldo de API';

  @override
  String get extensions => 'Extensiones';

  @override
  String get privacyGuard => 'Hook de privacidad en Rust';

  @override
  String get privacyGuardHelp =>
      'Bloquea los secretos y las direcciones de correo que detecta en los mensajes. Requiere crabforge-cli en el PATH del cliente.';

  @override
  String get requestRedaction => 'Ocultar datos en solicitudes salientes';

  @override
  String get requestRedactionHelp =>
      'Oculta claves de API comunes, tokens Bearer, claves privadas y direcciones de correo en el JSON antes de reenviarlo. Desactiva las cargas multipart mientras esté activo.';

  @override
  String get requestRedactionRunning =>
      'Detén la puerta de enlace para cambiar los ajustes de ocultación.';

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
  String get syncSaved => 'Destino guardado';

  @override
  String get syncSave => 'Guardar este destino';

  @override
  String get syncReplace => 'Reemplazar el destino guardado';

  @override
  String get syncSaveHelp =>
      'Al aplicar la sincronización se guardan las credenciales en este dispositivo. La sincronización programada requiere que la puerta de enlace esté activa.';

  @override
  String get syncInterval => 'Intervalo de sincronización';

  @override
  String get syncManual => 'Solo manual';

  @override
  String get syncNow => 'Sincronizar ahora';

  @override
  String get syncForget => 'Olvidar destino';

  @override
  String get syncFailed => 'La última sincronización falló.';

  @override
  String get syncLast => 'Última sincronización correcta';

  @override
  String get syncNext => 'Próximo intento';

  @override
  String get syncRetryAfter => 'Se puede reintentar a partir de';

  @override
  String get syncUnavailable =>
      'No se pudieron leer las credenciales guardadas. Puedes sincronizar una sola vez u olvidar este destino y volver a guardarlo.';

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
  String get syncHooks => 'Sincronizar definiciones de hooks';

  @override
  String get syncHooksHelp =>
      'Sincroniza comandos, eventos, filtros y tiempos de espera. Las asignaciones a clientes y proyectos se guardan en este dispositivo. Revisa cada comando descargado antes de asignarlo.';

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
  String get syncEnvironment => 'Sincronizar nombres de variables';

  @override
  String get syncEnvironmentHelp =>
      'Solo se comparten los nombres. Los valores y las asignaciones a clientes permanecen en este dispositivo. Introduce un valor local antes de asignar una variable descargada.';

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
  String get skillGroups => 'Grupos de habilidades';

  @override
  String get editSkillGroup => 'Editar grupo de habilidades';

  @override
  String get skillGroupHelp =>
      'Las habilidades seleccionadas se moverán de su grupo anterior a este. Se mantienen las asignaciones a clientes.';

  @override
  String get ungroupSkills => 'Disolver grupo';

  @override
  String get ungroupedSkills => 'Sin grupo';

  @override
  String get noMatchingSkills => 'No se encontraron habilidades';

  @override
  String get skillGroupsSkipped =>
      'Se omitieron los cambios de grupos. Comprueba que todas las habilidades estén disponibles y revisa los grupos nuevos o incompatibles.';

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
  String get mcpOAuthClient => 'ID de cliente OAuth público (opcional)';

  @override
  String get mcpAccountLabel => 'Nombre de la cuenta';

  @override
  String get mcpAddAccount => 'Añadir cuenta';

  @override
  String get mcpExpired => 'Vuelve a iniciar sesión para recuperar el acceso';

  @override
  String get mcpOAuthHelp =>
      'Inicia sesión en el navegador. Mientras dure la sesión, solo el propietario de la puerta de enlace en este dispositivo podrá usar el servidor. Deja el ID en blanco para el registro automático.';

  @override
  String get assignMcpServer => 'Asignar a este proyecto';

  @override
  String get unassignMcpServer => 'Quitar la asignación de este proyecto';

  @override
  String get syncMcpLibrary => 'Sincronizar asignaciones';

  @override
  String get syncMcpDefinitions => 'Sincronizar definiciones de servidores';

  @override
  String get syncCommands => 'Sincronizar comandos de barra';

  @override
  String get syncSubagents => 'Sincronizar subagentes';

  @override
  String get syncResourcesHelp =>
      'Sincroniza las definiciones de tu biblioteca personal. Revisa las instrucciones descargadas antes de asignarlas a un cliente o proyecto. La vista previa muestra su tamaño y una huella abreviada.';

  @override
  String get syncResourcesSkipped =>
      'Se omitieron definiciones en uso, sensibles, incompatibles o pendientes de revisión';

  @override
  String get syncMcpDefinitionsHelp =>
      'Revisa las definiciones en la copia cifrada. Los servidores descargados están desactivados inicialmente. Las sesiones y asignaciones de proyectos se conservan en este dispositivo. Usa referencias a variables de entorno para las credenciales.';

  @override
  String get syncMcpDefinitionsSkipped =>
      'Servidores omitidos para conservar la configuración local o las credenciales';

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
  String get syncRuleDefinitions => 'Sincronizar reglas';

  @override
  String get syncSkills => 'Sincronizar habilidades';

  @override
  String get syncPlugins => 'Sincronizar paquetes de plugins';

  @override
  String get syncPluginsHelp =>
      'Combina carpetas completas de plugins en la copia cifrada. Revisa los archivos descargados antes de asignarlos a un proyecto. Los orígenes, las instalaciones y las asignaciones se conservan en este dispositivo.';

  @override
  String get syncSkillsHelp =>
      'Sincroniza grupos, SKILL.md y archivos auxiliares, incluidos los scripts. Las rutas de origen y las asignaciones de clientes se guardan en este dispositivo. Revisa los archivos descargados antes de asignar una habilidad.';

  @override
  String get syncRuleDefinitionsHelp =>
      'Sincroniza el texto Markdown y los patrones de archivo. Las reglas descargadas quedan sin asignar. Revisa su contenido y alcance antes de elegir clientes. Las reglas sin patrones se aplican a todas las conversaciones.';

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
  String get instructionSets => 'Conjuntos de instrucciones';

  @override
  String get linkInstructions => 'Vincular un archivo Markdown';

  @override
  String get linkedInstructionsHelp =>
      'Al publicar se lee el contenido actual del archivo. Los conjuntos vinculados se quedan en este dispositivo. Edita el archivo original para cambiar el texto.';

  @override
  String get followInstructions =>
      'Actualizar este cliente cuando cambien los archivos vinculados';

  @override
  String get stopFollowingInstructions =>
      'Detener las actualizaciones automáticas de archivos';

  @override
  String get instructionSetIdHelp =>
      'Usa un ID único de hasta 128 caracteres. Empieza por A–Z, a–z o 0–9. También se permiten puntos, guiones y guiones bajos.';

  @override
  String get addInstructionSet => 'Nuevo conjunto de instrucciones';

  @override
  String get editInstructionSet => 'Editar conjunto de instrucciones';

  @override
  String get instructionSetHelp =>
      'Los conjuntos activos se combinan en orden para los clientes elegidos. Revisa el resultado antes de sustituir las instrucciones administradas de este cliente.';

  @override
  String get instructionExtra => 'Instrucciones adicionales del cliente';

  @override
  String get publishInstructions => 'Publicar instrucciones';

  @override
  String get noInstructions =>
      'No hay instrucciones seleccionadas para este cliente';

  @override
  String get syncInstructions => 'Sincronizar conjuntos de instrucciones';

  @override
  String get syncInstructionsHelp =>
      'Sincroniza nombres y Markdown. Los conjuntos descargados se desactivan por defecto. Las asignaciones, los añadidos y la publicación son locales.';

  @override
  String get moveEarlier => 'Subir';

  @override
  String get moveLater => 'Bajar';

  @override
  String get antigravitySharedInstructions =>
      'Antigravity y agy comparten este archivo. Al publicar la memoria aquí, ambos clientes podrán leer las notas globales y las de agy.';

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
  String get mcpGeneration => 'Generación de imágenes y vídeos por MCP';

  @override
  String get mcpImageModel => 'Modelo de generación de imágenes';

  @override
  String get mcpVideo => 'Permitir la generación de vídeos';

  @override
  String get mcpVideoModel => 'Modelo de generación de vídeos';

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
  String get managedSearch =>
      'Usar la búsqueda de la puerta de enlace en los chats';

  @override
  String get managedSearchHelp =>
      'Usa este plan para búsquedas web en tiempo real en los chats y Codex. Las cuentas fijadas y las búsquedas en caché o en el índice conservan su ruta original.';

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
  String get nativePluginRegistry => 'Registro de complementos nativos';

  @override
  String get nativePluginOpenIndex => 'Abrir archivo de registro';

  @override
  String get nativePluginSearch => 'Buscar complementos';

  @override
  String get nativePluginNoResults => 'No hay complementos que coincidan';

  @override
  String get nativePluginUnavailable =>
      'No hay un ejecutable para esta plataforma';

  @override
  String get nativePluginDigest =>
      'SHA-256 de la versión publicada por el autor';

  @override
  String get nativePluginRuntime => 'Seleccionar el entorno de ejecución local';

  @override
  String get pluginLocalProfile =>
      'Permitir que el complemento use mi sesión de la CLI';

  @override
  String get pluginVerifiedBundle =>
      'He verificado el paquete. Usar el SHA-256 incluido.';

  @override
  String get pluginStandardBilling =>
      'La API estándar de Z.ai o BigModel se factura por separado. No uses una clave de Coding Plan.';

  @override
  String get pluginFreeModels =>
      'OpenCode CLI · solo modelos de chat gratuitos de Zen';

  @override
  String get nativePluginTrust =>
      'Este ejecutable se iniciará con tus permisos de usuario. Verifica al editor antes de instalarlo.';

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
  String get syncProfiles => 'Sincronizar perfiles de modelos';

  @override
  String get syncProviders => 'Sincronizar proveedores';

  @override
  String get syncProvidersHelp =>
      'Sincroniza las direcciones de API HTTPS y los catálogos de modelos. Los nuevos proveedores se añaden desactivados. Las claves y sesiones se conservan en este dispositivo. Cambiar la dirección o eliminar un proveedor en otro dispositivo no afecta al proveedor local.';

  @override
  String get syncProvidersSkipped =>
      'Se omitieron proveedores locales, incompatibles o eliminados en un dispositivo';

  @override
  String get syncSettings => 'Sincronizar ajustes de la puerta de enlace';

  @override
  String get syncAgents => 'Sincronizar modelos actuales';

  @override
  String get syncAgentsHelp =>
      'Sincroniza el modelo y el nivel de razonamiento compatible de los clientes conectados. Revisa los cambios antes de aplicarlos. Las cuentas y listas guardadas se gestionan aparte.';

  @override
  String get syncAgentsSkipped =>
      'Se omitieron los clientes con selecciones privadas o no disponibles';

  @override
  String get syncAgentFiles => 'Sincronizar preferencias de clientes';

  @override
  String get syncAgentFilesHelp =>
      'Combina las preferencias compatibles en la configuración existente de Claude Code, Codex y Pi. Revisa los cambios de permisos y aislamiento antes de aplicarlos. La sincronización programada los omite. Las cuentas y los modelos se quedan en el dispositivo.';

  @override
  String get syncAgentFilesSkipped => 'Archivos y preferencias omitidos';

  @override
  String get geminiGatewayHelp =>
      'Guarda este modelo para agent gemini --saved. La puerta de enlace usa un perfil independiente de Gemini CLI y conserva tus ajustes de inicio de sesión de Google.';

  @override
  String get agyGatewayHelp =>
      'Guarda este modelo para agent agy --saved. Ejecuta agent agy sin opciones para usar tu cuenta de Google. Los ajustes de Antigravity CLI se conservan en este dispositivo.';

  @override
  String get agySubagent => 'Modelo de subagentes';

  @override
  String get agyFastTools => 'Herramientas por lotes';

  @override
  String get agyFastToolsHelp =>
      'Para proyectos de confianza. Antigravity CLI y la aplicación de escritorio pueden buscar, leer y editar archivos, ejecutar comandos y añadir un resumen del proyecto a las sesiones nuevas. Reinicia Antigravity tras el cambio.';

  @override
  String get agyRequestedModel => 'Usar el modelo solicitado por agy';

  @override
  String get agySubagentHelp =>
      'Redirige las solicitudes de modelos Gemini integrados de los subagentes, los agentes del enjambre y la sesión principal. Si la ruta no está disponible o la clave no tiene acceso, se usa el modelo solicitado.';

  @override
  String get syncSettingsHelp =>
      'Sincroniza los tiempos de espera del enrutamiento, los modelos multimedia y las preferencias de búsqueda. Las credenciales, el acceso a la red y los ajustes de privacidad se conservan en este dispositivo.';

  @override
  String get searchFallbacks =>
      'Proveedores y modelos de búsqueda alternativos';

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
  String get syncUsage => 'Sincronizar uso';

  @override
  String get syncUsageHelp =>
      'Activa primero el historial local. WebDAV o S3 guarda archivos diarios cifrados durante 90 días. Se comparten proveedores de API, modelos, nombres de clientes, horas, estados, recuentos de tokens, costes y cuotas. Las suscripciones personales, instrucciones, claves y sesiones quedan en el dispositivo.';

  @override
  String get sharedUsage => 'Uso entre dispositivos';

  @override
  String get byDevice => 'Por dispositivo';

  @override
  String get thisDevice => 'Este dispositivo';

  @override
  String get quotaHistory => 'Historial de cuotas';

  @override
  String get noQuotaHistory =>
      'No hay lecturas de cuotas en los últimos 45 días.';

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
  String get chatgptSubscription => 'Suscripción a ChatGPT · Codex';

  @override
  String get chatgptSubscriptionHelp =>
      'Inicia sesión en Codex para usar ChatGPT en este dispositivo. Las claves con nombre no tienen acceso a la cuenta.';

  @override
  String get chatgptConnect => 'Conectar ChatGPT';

  @override
  String get codexLocalFound => 'Sesión de ChatGPT detectada en Codex';

  @override
  String get codexLocalAdd => 'Añadir suscripción existente';

  @override
  String get codexLocalLinked => 'Conectado a Codex local';

  @override
  String get codexLocalHelp =>
      'Solo el propietario local puede usar la cuota de ChatGPT de Codex. Desconectar mantiene la sesión en Codex.';

  @override
  String get codexLocalUnavailable =>
      'La cuenta vinculada ha cambiado o ha cerrado sesión. Vuelve a iniciar sesión en Codex o desconecta para añadir la cuenta actual.';

  @override
  String get codexLocalMissing =>
      'No se detectó una sesión de ChatGPT. Inicia sesión en Codex y recarga o inicia sesión aquí por separado.';

  @override
  String get codexLocalCheckFailed =>
      'No se pudo comprobar la sesión de Codex. Recarga o inicia sesión aquí por separado.';

  @override
  String get chatgptConnected =>
      'Hay un perfil local de Codex configurado. Actualiza la lista de modelos para comprobar el acceso.';

  @override
  String get chatgptDeviceHelp =>
      'Abre la dirección de verificación en un dispositivo de confianza e introduce este código de un solo uso. Crabforge detectará el inicio de sesión.';

  @override
  String get chatgptBrowserHelp =>
      'Termina de iniciar sesión en el sitio web de OpenAI. Crabforge lo detectará automáticamente.';

  @override
  String get chatgptUseDeviceCode => 'Usar código de dispositivo';

  @override
  String get chatgptOpenVerification => 'Iniciar sesión en OpenAI';

  @override
  String get antigravitySubscriptionHelp =>
      'Usa tu cuenta de Google en la CLI oficial. Para usar modelos de la pasarela, selecciona Antigravity CLI en la configuración rápida.';

  @override
  String get agyDisconnectProfile => 'Cerrar la sesión del perfil anterior';

  @override
  String get planConsole => 'Abrir consola de suscripción';

  @override
  String get chatgptCopyUrl => 'Copiar dirección de verificación';

  @override
  String get chatgptCopyCode => 'Copiar código de dispositivo';

  @override
  String get chatgptDisconnect => 'Cerrar sesión';

  @override
  String get mcpAddExecutable => 'Añadir ejecutable nativo';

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
  String get providerPresets => 'Proveedores de API';

  @override
  String get searchProviders => 'Buscar proveedores configurados';

  @override
  String get noMatchingProviders =>
      'No hay proveedores que coincidan con la búsqueda.';

  @override
  String providerModelCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count modelos',
      one: '1 modelo',
    );
    return '$_temp0';
  }

  @override
  String providerRouting(String id) {
    return 'Enrutar solicitudes mediante $id';
  }

  @override
  String get webVerifiedStatus => 'Inicio de sesión verificado';

  @override
  String get removeProvider => 'Quitar proveedor';

  @override
  String get webProviders => 'Proxy del navegador';

  @override
  String get directApi => 'API directa';

  @override
  String get directApiHelp =>
      'Usa la API publicada por el proveedor para las solicitudes habituales de la pasarela. Las credenciales de API y la facturación se gestionan por separado de la cuenta web.';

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
  String get importOfflineModel => 'Importar modelo GGUF';

  @override
  String get localAgent => 'Agente local';

  @override
  String get localAgentSetup =>
      'Elige las habilidades o una carpeta que el agente pueda leer durante esta sesión.';

  @override
  String get localAgentFolder => 'Elegir carpeta de solo lectura';

  @override
  String get localAgentSkillLabel => 'Habilidades';

  @override
  String get localAgentBegin => 'Iniciar sesión';

  @override
  String get localAgentReset => 'Nueva sesión';

  @override
  String get localAgentPrompt => 'Enviar un mensaje al agente local';

  @override
  String get localAgentWebModel => 'Modelo de consulta web';

  @override
  String get localAgentWebPrimaryHelp =>
      'Este sitio puede recibir la conversación y los resultados de los archivos y habilidades que autorices a continuación.';

  @override
  String get localAgentWebOff => 'Desactivado';

  @override
  String get localAgentWebHelp =>
      'Empieza el mensaje con /web para enviar solo esa pregunta al sitio seleccionado.';

  @override
  String get localAgentWebHint => '/web tu pregunta';

  @override
  String get agentReview => 'Revisión web';

  @override
  String get agentReviewGoal => 'Objetivo';

  @override
  String get agentReviewExcerpt => 'Fragmento de código';

  @override
  String get agentReviewFormat => 'Formato de respuesta (opcional)';

  @override
  String get agentReviewPrivacy =>
      'Comprueba la vista previa anonimizada antes de copiarla y envíala desde tu navegador. No se leen credenciales.';

  @override
  String get agentReviewCopy => 'Copiar solicitud';

  @override
  String get agentReviewReply => 'Pegar respuesta web';

  @override
  String get agentReviewImport => 'Importar y continuar';

  @override
  String get agentReviewSkip => 'Omitir revisión web';

  @override
  String get agentReviewDiscard => 'Descartar revisión';

  @override
  String get agentReviewPause => 'Pausar';

  @override
  String get agentReviewResume => 'Reintentar con el modelo';

  @override
  String get agentReviewSaved =>
      'Respuesta guardada localmente. Reintentar puede generar otro cargo.';

  @override
  String get agentReviewContext =>
      'Cifrado en este dispositivo. Al continuar, el modelo elegido recibe la solicitud y el contexto de la sesión.';

  @override
  String get localAgentSend => 'Enviar';

  @override
  String get localAgentStop => 'Detener respuesta';

  @override
  String get localAgentOutputLimit => 'El modelo alcanzó su límite de salida.';

  @override
  String get localAgentYou => 'Tú';

  @override
  String get localAgentClose => 'Cerrar sesión';

  @override
  String get offlineModelId => 'ID del modelo';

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
  String get routeAwaiting => 'Esperando al proveedor';

  @override
  String get routeCancelled => 'Cancelada antes de recibir respuesta';

  @override
  String get routeUnknownClient => 'Cliente desconocido';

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
  String get routeRequests => 'Solicitudes registradas';

  @override
  String get routeInProgress => 'En curso';

  @override
  String get routeAdditionalAttempts => 'Intentos adicionales';

  @override
  String get routeFailedRequests => 'Solicitudes fallidas';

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
