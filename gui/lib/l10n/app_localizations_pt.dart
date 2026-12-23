// ignore: unused_import
import 'package:intl/intl.dart' as intl;

import 'app_localizations.dart';

// ignore_for_file: type=lint

/// The translations for Portuguese (`pt`).
class AppLocalizationsPt extends AppLocalizations {
  AppLocalizationsPt([String locale = 'pt']) : super(locale);

  @override
  String get subscriptionUsage => 'Utilização da subscrição';

  @override
  String get registerSubscriptionPlugin => 'Registrar plugin de assinatura';

  @override
  String get connectCopilot => 'Conectar o GitHub Copilot';

  @override
  String get copilotAdapterFile =>
      'Selecionar o adaptador do Crabforge para Copilot';

  @override
  String get copilotRuntimeFile => 'Selecionar o executável oficial do Copilot';

  @override
  String get subscriptionPluginTrust =>
      'Registre apenas executáveis locais de confiança.';

  @override
  String get subscriptionPluginBrowser => 'Conclua o login no navegador.';

  @override
  String get subscriptionQuotaUnknown => 'Cota restante indisponível';

  @override
  String get subscriptionAccountUnavailable => 'Status da conta indisponível';

  @override
  String get providerAdvanced => 'Configurações avançadas';

  @override
  String get providerProtocol => 'Protocolo da API';

  @override
  String get providerApiKey => 'Chave da API (opcional)';

  @override
  String get invalidProviderApiKey =>
      'Insira até 4096 caracteres ASCII imprimíveis sem espaços.';

  @override
  String get customProvider => 'Provedor personalizado';

  @override
  String get providerApiKeyHelp =>
      'Armazenada na pasta de dados local do Crabforge. Deixe em branco para manter a chave atual.';

  @override
  String get quickClientSetup => 'Configuração rápida de clientes';

  @override
  String get quickClientSetupHelp =>
      'Escolha um cliente detectado para ver um provedor recomendado e conectá-lo a este gateway.';

  @override
  String get clientCliReady => 'CLI detectada';

  @override
  String get clientAppReady => 'Aplicativo de desktop detectado';

  @override
  String get clientProfileFound => 'Perfil local encontrado';

  @override
  String get clientNotDetected => 'CLI não detectada';

  @override
  String get clientInstallGuide => 'Guia de instalação';

  @override
  String configureProvider(String name) {
    return 'Configurar $name';
  }

  @override
  String get copyLaunchCommand => 'Copiar comando de inicialização';

  @override
  String get clientLaunchHelp =>
      'Inicie o gateway e execute o comando copiado no seu projeto.';

  @override
  String get clientFixedPort =>
      'Defina uma porta de escuta fixa em Gateway para configurar clientes ou copiar comandos de inicialização.';

  @override
  String get configureClient => 'Gravar configuração do cliente';

  @override
  String get configureClientHelp =>
      'Adicione o endereço do gateway e o catálogo de modelos à configuração do cliente. Use o local padrão ou escolha um arquivo existente.';

  @override
  String get chooseClientConfig => 'Escolher arquivo';

  @override
  String get openCodeConfigured =>
      'No OpenCode, execute /reload. Use /connect para informar a chave do gateway e /models para escolher um modelo do Crabforge.';

  @override
  String get harnessConfigured =>
      'Defina a chave do gateway em CRABFORGE_API_KEY para settings.yaml ou em CRABFORGE_GATEWAY_KEY para um patch do Cordis. Reabra o DeepSeek Harness.';

  @override
  String get shellClientConfigured =>
      'Execute o comando copiado no terminal para abrir essa configuração com a chave do gateway.';

  @override
  String get clientCommandCopied => 'Comando de inicialização copiado';

  @override
  String get clientConnectionSettings => 'Configurações de conexão';

  @override
  String get harnessSetupHelp =>
      'No DeepSeek Harness, abra Configurações → Modelos e adicione um provedor personalizado. Use o ID do provedor, a URL base, o protocolo e o ID do modelo abaixo. Cole a chave de cliente do Crabforge.';

  @override
  String get workBuddySetupHelp =>
      'No WorkBuddy, abra Configurações → Modelos → Adicionar modelo e escolha Personalizado. Ative o protocolo personalizado nas configurações avançadas. Cole o endpoint, o ID exato do modelo e a chave de cliente do Crabforge. Ative as chamadas de ferramentas para tarefas do agente.';

  @override
  String get harnessGatewayHelp =>
      'Inicie o gateway para copiar a chave de cliente.';

  @override
  String get accountUsage => 'Contas e saldos';

  @override
  String get agyUsageHelp =>
      'Depois de entrar na Antigravity CLI, use /usage para consultar as cotas dos modelos e os horários de renovação ou /credits para ver seu saldo de créditos de IA.';

  @override
  String get agyOpenCli => 'Abrir Antigravity CLI';

  @override
  String get agyManualSignIn => 'Iniciar sessão com código de autorização';

  @override
  String get agyAuthorizationHelp =>
      'Se a CLI não puder abrir um navegador, abra o endereço do Google que ela exibe e digite o código de autorização na CLI. O Google determina quais contas e regiões podem iniciar sessão.';

  @override
  String get agySignInRequired =>
      'Abra a Antigravity CLI e entre na sua conta. Depois, atualize o uso aqui.';

  @override
  String get agyLaunchFailed =>
      'Não foi possível abrir a Antigravity CLI. Verifique o terminal e as configurações do Antigravity.';

  @override
  String get agySharedGateway =>
      'A Antigravity CLI usa o gateway do aplicativo para computador. Para usar sua Conta do Google, desative esse gateway ou entre em contato com o administrador. Você ainda pode iniciar um modelo do Crabforge diretamente.';

  @override
  String get usageRefresh => 'Atualizar uso';

  @override
  String get usageApiBlocked =>
      'O provedor informou que o saldo é insuficiente para solicitações de API.';

  @override
  String get usageApiBalance => 'Saldo da API';

  @override
  String get extensions => 'Extensões';

  @override
  String get privacyGuard => 'Hook de privacidade em Rust';

  @override
  String get privacyGuardHelp =>
      'Bloqueia segredos e endereços de e-mail detectados nas mensagens. Requer crabforge-cli no PATH do cliente.';

  @override
  String get requestRedaction => 'Ocultar dados nas solicitações enviadas';

  @override
  String get requestRedactionHelp =>
      'Oculta chaves de API comuns, tokens Bearer, chaves privadas e e-mails no JSON antes do envio. Os uploads multipart ficam desativados durante a ocultação.';

  @override
  String get requestRedactionRunning =>
      'Pare o gateway para alterar as configurações de ocultação.';

  @override
  String get noSubscriptionUsage =>
      'Não foram comunicados períodos de utilização para esta chave.';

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
    return 'Reinicia em $time';
  }

  @override
  String get quotaSeparate => 'Limite separado ou cobrança por excesso';

  @override
  String quotaWindow(String kind) {
    String _temp0 = intl.Intl.selectLogic(kind, {
      'allowance': 'Limite',
      'month': 'Mês',
      'session': 'Limite da sessão',
      'extra': 'Utilização adicional',
      'monthly': 'Créditos mensais',
      'purchased': 'Créditos comprados',
      'free': 'Créditos gratuitos',
      'credits': 'créditos',
      'videos': 'vídeos',
      'other': 'Limite',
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
  String get memorySync => 'Sincronizar memórias';

  @override
  String get backupBucket => 'Bucket do S3 e pasta';

  @override
  String get backupAzureContainer => 'Conta, contêiner e pasta do Azure';

  @override
  String get backupAzureEndpoint =>
      'URL do ponto de extremidade do Blob (opcional)';

  @override
  String get backupAzureCredential =>
      'URL SAS do contêiner, token SAS ou chave da conta';

  @override
  String get backupEndpoint => 'URL do serviço (opcional na AWS)';

  @override
  String get backupRegion => 'Região de assinatura (opcional)';

  @override
  String get backupPathStyle => 'Incluir o nome do bucket no caminho da URL';

  @override
  String get backupAccessKey => 'ID da chave de acesso';

  @override
  String get backupSecretKey => 'Chave de acesso secreta';

  @override
  String get backupRepository => 'Repositório privado do GitHub e pasta';

  @override
  String get backupBranch => 'Branch (opcional)';

  @override
  String get backupToken =>
      'Token com acesso de leitura e gravação ao conteúdo';

  @override
  String get memorySyncUrl => 'URL da pasta ou cópia de segurança WebDAV';

  @override
  String get memorySyncUser => 'Utilizador WebDAV (opcional)';

  @override
  String get memorySyncPassword => 'Palavra-passe WebDAV';

  @override
  String get memorySyncPassphrase => 'Frase-passe da cópia de segurança';

  @override
  String get memorySyncPreview => 'Pré-visualizar';

  @override
  String get memorySyncApply => 'Sincronizar';

  @override
  String get memorySyncComplete => 'Sincronização concluída';

  @override
  String get syncSaved => 'Destino salvo';

  @override
  String get syncSave => 'Salvar este destino';

  @override
  String get syncReplace => 'Substituir o destino salvo';

  @override
  String get syncSaveHelp =>
      'Ao aplicar a sincronização, as credenciais são salvas neste dispositivo. A sincronização agendada exige que o gateway esteja ativo.';

  @override
  String get syncInterval => 'Intervalo de sincronização';

  @override
  String get syncManual => 'Somente manual';

  @override
  String get syncNow => 'Sincronizar agora';

  @override
  String get syncForget => 'Esquecer destino';

  @override
  String get syncFailed => 'A última sincronização falhou.';

  @override
  String get syncLast => 'Última sincronização bem-sucedida';

  @override
  String get syncNext => 'Próxima tentativa';

  @override
  String get syncRetryAfter => 'Nova tentativa disponível a partir de';

  @override
  String get syncUnavailable =>
      'Não foi possível ler as credenciais salvas. Você pode sincronizar uma única vez ou esquecer este destino e salvá-lo novamente.';

  @override
  String memorySyncChanges(
    String downloaded,
    String updated,
    String removed,
    String uploaded,
  ) {
    return 'Transferir $downloaded · Atualizar $updated · Remover $removed · Enviar $uploaded';
  }

  @override
  String get memoryTidy => 'Organização noturna da memória';

  @override
  String get memoryTidyHelp =>
      'Quando ativada, a organização começa depois das 3:00 da madrugada, hora local. O gateway envia as memórias guardadas para a rota de modelo escolhida para detetar notas duplicadas e desatualizadas. As memórias escritas manualmente ou fixadas estão protegidas.';

  @override
  String get memoryTidyRun => 'Organizar agora';

  @override
  String get memoryTidyUndo => 'Desfazer a última organização';

  @override
  String memoryTidyChanged(String count) {
    return 'Memórias alteradas ($count)';
  }

  @override
  String memoryTidyRestored(String count) {
    return 'Alterações desfeitas ($count)';
  }

  @override
  String get interfaceFont => 'Fonte da interface';

  @override
  String get importSlashCommands => 'Importar comandos de barra';

  @override
  String get commandImportSource =>
      'Arquivo Markdown ou TOML, pasta local ou URL Git';

  @override
  String get commandChooseFile => 'Escolher arquivo de comando';

  @override
  String get projectHookAssignment => 'Editar atribuição do hook ao projeto';

  @override
  String get sharedSubagents => 'Subagentes compartilhados';

  @override
  String get importSubagents => 'Importar subagentes';

  @override
  String get subagentImportSource =>
      'Arquivo Markdown, pasta local ou URL do Git';

  @override
  String get subagentChooseFile => 'Escolher arquivo Markdown';

  @override
  String get subagentChooseFolder => 'Escolher pasta de origem';

  @override
  String get subagentScanSource => 'Examinar a origem';

  @override
  String get subagentImportTruncated =>
      'Apenas parte da origem foi examinada. Escolha uma pasta menor para ver mais arquivos.';

  @override
  String subagentImportStatus(String status) {
    String _temp0 = intl.Intl.selectLogic(status, {
      'update': 'Atualização disponível',
      'unchanged': 'Já importado',
      'edited': 'Alterações locais preservadas',
      'other': '',
    });
    return '$_temp0';
  }

  @override
  String get findNativeResources => 'Buscar arquivos existentes';

  @override
  String get noNativeResources => 'Nenhum arquivo existente encontrado';

  @override
  String get nativeResourceScanLimit =>
      'Os primeiros 512 arquivos encontrados são exibidos.';

  @override
  String get adoptResourceDetails =>
      'O Crabforge gerenciará este arquivo no local atual. Remover a atribuição ao cliente pode excluir o arquivo se ele estiver intacto.';

  @override
  String get agentSubagents => 'Subagentes';

  @override
  String get agentCommands => 'Comandos de barra';

  @override
  String get addSubagent => 'Adicionar subagente';

  @override
  String get addSlashCommand => 'Adicionar comando de barra';

  @override
  String get resourceUserScope => 'Perfis de usuário';

  @override
  String get noAgentResources => 'Nenhuma entrada salva';

  @override
  String get resourcePlacements => 'Detalhes da publicação';

  @override
  String get agentResourceName => 'Nome';

  @override
  String get agentResourceDescription => 'Descrição';

  @override
  String get agentResourcePrompt => 'Instrução';

  @override
  String get resourceSkillNames => 'Nomes das habilidades, um por linha';

  @override
  String get resourceMcpNames => 'Nomes dos servidores MCP, um por linha';

  @override
  String get commandArgumentHelp =>
      'Use \$ARGUMENTS para todos os argumentos e \$1, \$2, etc. para argumentos individuais em clientes compatíveis.';

  @override
  String get agentHooks => 'Hooks';

  @override
  String get syncHooks => 'Sincronizar definições de hooks';

  @override
  String get syncHooksHelp =>
      'Sincronize comandos, eventos, filtros e tempos de espera. As atribuições a clientes e projetos permanecem neste dispositivo. Confira cada comando baixado antes de atribuí-lo.';

  @override
  String get addHook => 'Adicionar hook';

  @override
  String get editHook => 'Editar hook';

  @override
  String get adoptHook => 'Adotar hook';

  @override
  String get noHooks => 'Nenhum hook salvo';

  @override
  String get installedHooks => 'Hooks nas configurações dos clientes';

  @override
  String get removeInstalledHook => 'Remover hook instalado';

  @override
  String get hookBackups => 'Backups de hooks';

  @override
  String get restoreHookBackup => 'Restaurar backup do hook';

  @override
  String get hookBackupRestored => 'Restaurado';

  @override
  String get hookBackupChanged => 'As configurações do cliente mudaram';

  @override
  String get hookBackupUnavailable => 'Perfil ou arquivo original indisponível';

  @override
  String get hookName => 'Nome do hook';

  @override
  String get hookDescription => 'Descrição (opcional)';

  @override
  String get hookEvent => 'Evento';

  @override
  String get hookMatcher => 'Filtro';

  @override
  String get hookAllTools => 'Todas as ferramentas';

  @override
  String get hookShellTool => 'Comandos do shell';

  @override
  String get hookEditTool => 'Edições de arquivos';

  @override
  String get hookCommand => 'Comando executado pelo cliente';

  @override
  String get hookTimeout => 'Tempo limite em segundos (opcional)';

  @override
  String get hookTurnEnd => 'Fim do turno';

  @override
  String get hookAfterTool => 'Após usar a ferramenta';

  @override
  String get hookBeforeTool => 'Antes de usar a ferramenta';

  @override
  String get hookPrompt => 'Envio da mensagem';

  @override
  String get hookSessionStart => 'Início da sessão';

  @override
  String get hookExisting => 'Já existe um hook idêntico';

  @override
  String get hookConflict => 'Hooks existentes preservados';

  @override
  String get agentEnvironment => 'Variáveis de ambiente';

  @override
  String get syncEnvironment => 'Sincronizar nomes de variáveis';

  @override
  String get syncEnvironmentHelp =>
      'Somente os nomes são compartilhados. Os valores e as atribuições a clientes ficam neste dispositivo. Insira um valor local antes de atribuir uma variável baixada.';

  @override
  String get noEnvironmentVariables => 'Nenhuma variável salva';

  @override
  String get addVariable => 'Adicionar variável';

  @override
  String get editVariable => 'Editar variável';

  @override
  String get variableName => 'Nome da variável';

  @override
  String get variableValue => 'Valor';

  @override
  String get showVariableValue => 'Mostrar valor';

  @override
  String get hideVariableValue => 'Ocultar valor';

  @override
  String get nativeVariableExists => 'Já definida';

  @override
  String get nativeVariableConflict => 'Valor existente preservado';

  @override
  String get memoryLibrary => 'Memória';

  @override
  String get agentRules => 'Regras';

  @override
  String get agentSkills => 'Habilidades';

  @override
  String get skillGroups => 'Grupos de habilidades';

  @override
  String get editSkillGroup => 'Editar grupo de habilidades';

  @override
  String get skillGroupHelp =>
      'As habilidades selecionadas passam do grupo anterior para este. As atribuições a clientes são mantidas.';

  @override
  String get ungroupSkills => 'Desfazer grupo';

  @override
  String get ungroupedSkills => 'Sem grupo';

  @override
  String get noMatchingSkills => 'Nenhuma habilidade encontrada';

  @override
  String get skillGroupsSkipped =>
      'As alterações dos grupos foram ignoradas. Verifique a disponibilidade das habilidades e revise os grupos novos ou incompatíveis.';

  @override
  String get importSkill => 'Importar habilidade';

  @override
  String get applySkills => 'Aplicar habilidades';

  @override
  String get noSkills => 'Nenhuma habilidade importada';

  @override
  String get editSkill => 'Editar atribuições da habilidade';

  @override
  String get skillSourceFolder => 'Pasta local ou URL do Git';

  @override
  String get checkSkillUpdate => 'Buscar atualizações';

  @override
  String get browseRepositorySkills => 'Explorar habilidades da origem';

  @override
  String get noRepositorySkills =>
      'Nenhuma outra habilidade disponível nesta origem.';

  @override
  String get dismissSkillCandidate => 'Ocultar habilidade';

  @override
  String get skillUpToDate => 'Os arquivos da habilidade estão atualizados.';

  @override
  String get skillUpdateAvailable =>
      'Há novos arquivos da habilidade. Importe-os novamente para aplicá-los.';

  @override
  String get skillRemovedUpstream =>
      'A pasta selecionada não contém mais SKILL.md.';

  @override
  String get installedSkills => 'Habilidades instaladas';

  @override
  String get adoptSkill => 'Gerenciar no Crabforge';

  @override
  String get adoptSkillHint =>
      'O Crabforge salvará uma cópia dos arquivos e gerenciará esta pasta. Remover a atribuição pode excluir a pasta se ela estiver intacta.';

  @override
  String get mcpLibrary => 'Biblioteca de MCP';

  @override
  String get mcpOAuthClient => 'ID do cliente OAuth público (opcional)';

  @override
  String get mcpAccountLabel => 'Nome da conta';

  @override
  String get mcpAddAccount => 'Adicionar conta';

  @override
  String get mcpExpired => 'Entre novamente para recuperar o acesso';

  @override
  String get mcpOAuthHelp =>
      'Entre pelo navegador. Durante a sessão, apenas o proprietário do gateway neste dispositivo pode usar o servidor. Deixe o ID em branco para o registro automático.';

  @override
  String get assignMcpServer => 'Atribuir a este projeto';

  @override
  String get unassignMcpServer => 'Remover atribuição deste projeto';

  @override
  String get syncMcpLibrary => 'Sincronizar atribuições';

  @override
  String get syncMcpDefinitions => 'Sincronizar definições de servidores';

  @override
  String get syncCommands => 'Sincronizar comandos de barra';

  @override
  String get syncSubagents => 'Sincronizar subagentes';

  @override
  String get syncResourcesHelp =>
      'Sincronize as definições da biblioteca pessoal. Confira as instruções baixadas antes de atribuí-las a um cliente ou projeto. A prévia mostra o tamanho e uma impressão digital abreviada.';

  @override
  String get syncResourcesSkipped =>
      'Definições em uso, confidenciais, incompatíveis ou aguardando revisão foram ignoradas';

  @override
  String get syncMcpDefinitionsHelp =>
      'Revise as definições no backup criptografado. Os servidores baixados ficam desativados inicialmente. Os logins e as atribuições de projetos permanecem neste dispositivo. Use referências a variáveis de ambiente para as credenciais.';

  @override
  String get syncMcpDefinitionsSkipped =>
      'Servidores ignorados para preservar as configurações locais ou as credenciais';

  @override
  String get refreshSkill => 'Reimportar arquivos';

  @override
  String get projectMcp => 'MCP do projeto';

  @override
  String get addMcpServer => 'Adicionar servidor MCP';

  @override
  String get editMcpServer => 'Editar servidor MCP';

  @override
  String get noMcpServers => 'Nenhum servidor MCP configurado';

  @override
  String get mcpServerName => 'Nome do servidor';

  @override
  String get mcpShared => 'Usar o roteador MCP quando ativado';

  @override
  String get mcpOnDemand =>
      'Acima de 10 ferramentas, carregar sob demanda em clientes sem busca de ferramentas';

  @override
  String get mcpSessionAgents =>
      'Permitir que clientes MCP locais pesquisem e leiam conversas e resultados de ferramentas destes agentes';

  @override
  String get mcpKeepAlive => 'Manter o servidor em execução quando ocioso';

  @override
  String get mcpIdle => 'Tempo limite de inatividade em segundos';

  @override
  String get mcpDisabledTools =>
      'Ferramentas desativadas, separadas por vírgulas';

  @override
  String get addRule => 'Adicionar regra';

  @override
  String get editRule => 'Editar regra';

  @override
  String get syncRules => 'Aplicar regras';

  @override
  String get syncRuleDefinitions => 'Sincronizar regras';

  @override
  String get syncSkills => 'Sincronizar habilidades';

  @override
  String get syncPlugins => 'Sincronizar pacotes de plugins';

  @override
  String get syncPluginsHelp =>
      'Mescle as pastas completas de plugins no backup criptografado. Revise os arquivos baixados antes de atribuí-los a um projeto. As origens, instalações e atribuições de projetos ficam neste dispositivo.';

  @override
  String get syncSkillsHelp =>
      'Sincronize grupos, SKILL.md e os arquivos de apoio, incluindo scripts. Os caminhos de origem e as atribuições de clientes ficam neste dispositivo. Confira os arquivos baixados antes de atribuir uma habilidade.';

  @override
  String get syncRuleDefinitionsHelp =>
      'Sincronize o conteúdo Markdown e os padrões de arquivo. As regras baixadas ficam sem atribuição. Confira o texto e o escopo antes de escolher os clientes. Regras sem padrões se aplicam a todas as conversas.';

  @override
  String get noRules => 'Nenhuma regra salva';

  @override
  String get ruleName => 'Nome da regra';

  @override
  String get ruleBody => 'Instruções em Markdown';

  @override
  String get rulePaths => 'Padrões de caminho (opcionais, um por linha)';

  @override
  String get ruleRequired => 'Este campo é obrigatório.';

  @override
  String ruleStatus(String value) {
    String _temp0 = intl.Intl.selectLogic(value, {
      'applied': 'Aplicada',
      'pending': 'Pendente',
      'removed': 'Removida',
      'conflict': 'Arquivo existente mantido',
      'other': 'Falha ao aplicar',
    });
    return '$_temp0';
  }

  @override
  String get agentSessions => 'Sessões locais';

  @override
  String get allAgents => 'Todos os agentes';

  @override
  String get noAgentSessions => 'Nenhuma sessão local encontrada';

  @override
  String unreadableSessions(int count) {
    return 'Ficheiros de sessão ilegíveis ($count)';
  }

  @override
  String get copySessionId => 'Copiar ID da sessão';

  @override
  String get sessionWorkingFolder => 'Pasta de trabalho';

  @override
  String get sessionProfileFolder => 'Pasta do perfil';

  @override
  String get distillTitle => 'Extrair memórias';

  @override
  String get distillPreview =>
      'Revise as mensagens do usuário abaixo antes de enviá-las à rota do modelo selecionado. As novas memórias serão salvas para revisão.';

  @override
  String get distillSend => 'Enviar ao modelo';

  @override
  String get distillEmpty => 'Nenhuma nova memória para revisar.';

  @override
  String get memorySourceQuote => 'Citação da sessão';

  @override
  String get agentInstructions => 'Instruções do utilizador';

  @override
  String get instructionSets => 'Conjuntos de instruções';

  @override
  String get linkInstructions => 'Vincular um arquivo Markdown';

  @override
  String get linkedInstructionsHelp =>
      'A publicação usa o conteúdo atual do arquivo. Os conjuntos vinculados ficam neste dispositivo. Edite o arquivo original para alterar o texto.';

  @override
  String get followInstructions =>
      'Atualizar este cliente quando os arquivos vinculados mudarem';

  @override
  String get stopFollowingInstructions =>
      'Parar atualizações automáticas de arquivos';

  @override
  String get instructionSetIdHelp =>
      'Use um ID único com até 128 caracteres. Comece por A–Z, a–z ou 0–9. Também pode usar pontos, hífenes e sublinhados.';

  @override
  String get addInstructionSet => 'Novo conjunto de instruções';

  @override
  String get editInstructionSet => 'Editar conjunto de instruções';

  @override
  String get instructionSetHelp =>
      'Os conjuntos ativos são combinados por ordem para os clientes escolhidos. Reveja o resultado antes de substituir as instruções geridas deste cliente.';

  @override
  String get instructionExtra => 'Instruções adicionais do cliente';

  @override
  String get publishInstructions => 'Publicar instruções';

  @override
  String get noInstructions =>
      'Não foram selecionadas instruções para este cliente';

  @override
  String get syncInstructions => 'Sincronizar conjuntos de instruções';

  @override
  String get syncInstructionsHelp =>
      'Sincroniza nomes e Markdown. Os conjuntos transferidos começam desativados. As atribuições, os complementos e a publicação ficam neste dispositivo.';

  @override
  String get moveEarlier => 'Mover para cima';

  @override
  String get moveLater => 'Mover para baixo';

  @override
  String get antigravitySharedInstructions =>
      'O Antigravity e o agy partilham este ficheiro. Se publicar a memória aqui, ambos os clientes poderão ler as notas globais e as do agy.';

  @override
  String get agentMemoryDigest => 'Memória do utilizador';

  @override
  String get agentMemoryDigestHelp =>
      'A publicação grava a memória global e a deste agente nas suas instruções de utilizador.';

  @override
  String get autoPublishAgentMemory => 'Publicar a memória diariamente';

  @override
  String get autoPublishAgentMemoryHelp =>
      'Atualiza diariamente o resumo das memórias ativas neste ficheiro enquanto o gateway está em execução.';

  @override
  String get agentMemoryDigestEmpty =>
      'Não há memórias globais ou deste agente ativas para publicar.';

  @override
  String get projectMemory => 'Memória do projeto';

  @override
  String get publishMemory => 'Publicar resumo';

  @override
  String get projectMemoryHelp =>
      'O resumo é gravado nas instruções do projeto. Qualquer pessoa com acesso ao arquivo pode lê-lo.';

  @override
  String get projectMemoryEmpty =>
      'Este projeto não tem memórias ativas para publicar.';

  @override
  String get searchMemories => 'Pesquisar na memória';

  @override
  String get unreadableMemories => 'Arquivos de memória ilegíveis';

  @override
  String get noMemoriesFound => 'Nenhum resultado na memória';

  @override
  String get addMemory => 'Adicionar à memória';

  @override
  String get editMemory => 'Editar memória';

  @override
  String get memoryScope => 'Escopo';

  @override
  String get memoryTags => 'Etiquetas, uma por linha';

  @override
  String get memoryWhy => 'Motivo (opcional)';

  @override
  String get memoryKindLabel => 'Tipo';

  @override
  String get memoryStateLabel => 'Estado';

  @override
  String get pinMemory => 'Fixar entrada';

  @override
  String memoryKind(String value) {
    String _temp0 = intl.Intl.selectLogic(value, {
      'profile': 'Perfil',
      'preference': 'Preferência',
      'rule': 'Regra',
      'reference': 'Referência',
      'fact': 'Fato',
      'procedure': 'Procedimento',
      'episode': 'Evento',
      'other': 'Tipo',
    });
    return '$_temp0';
  }

  @override
  String memoryState(String value) {
    String _temp0 = intl.Intl.selectLogic(value, {
      'active': 'Ativo',
      'candidate': 'Pendente',
      'archived': 'Arquivado',
      'superseded': 'Substituído',
      'other': 'Todos os estados',
    });
    return '$_temp0';
  }

  @override
  String get projectInstructions => 'Instruções do projeto';

  @override
  String get projectFolder => 'Pasta do projeto';

  @override
  String get openProject => 'Abrir projeto';

  @override
  String get restoreInstructions => 'Restaurar a versão anterior';

  @override
  String get relayFallback =>
      'Endereço do circuito de retransmissão alternativo (opcional)';

  @override
  String get listView => 'Visualização em lista';

  @override
  String get gridView => 'Visualização em grade';

  @override
  String get gatewayProtocol => 'Protocolo do gateway';

  @override
  String get nativeModelProtocol => 'Usar o protocolo nativo de cada modelo';

  @override
  String get roleModels => 'Modelos por função';

  @override
  String get roleModelId => 'ID do modelo';

  @override
  String get resetRole => 'Restaurar função';

  @override
  String get syncModelCatalog => 'Sincronizar catálogo de modelos';

  @override
  String get thinkingLevels => 'Níveis de raciocínio';

  @override
  String get sessionThinking => 'Nível de raciocínio da sessão';

  @override
  String get mcpVision => 'Reconhecimento de imagens via MCP';

  @override
  String get mcpGeneration => 'Geração de imagens e vídeos via MCP';

  @override
  String get mcpImageModel => 'Modelo de geração de imagens';

  @override
  String get mcpVideo => 'Permitir a geração de vídeos';

  @override
  String get mcpVideoModel => 'Modelo de geração de vídeos';

  @override
  String get mcpWebSearch => 'Pesquisa e leitura de páginas web';

  @override
  String get mcpWebSearchHelp =>
      'O Codex pode pesquisar com o roteador MCP desativado. Ative-o para disponibilizar as duas ferramentas via MCP.';

  @override
  String get mcpSearchCount => 'Número padrão de resultados';

  @override
  String get mcpMergeSearch => 'Combinar resultados com…';

  @override
  String get mcpFallbackSearch => 'Adicionar alternativa…';

  @override
  String get searchFallbackHelp =>
      'As alternativas são testadas em ordem. Se o serviço principal esgotar a cota ou o crédito ou atingir o limite de solicitações e todas as alternativas falharem, o gateway poderá tentar até dois outros provedores autorizados.';

  @override
  String get searchApiPlan => 'APIs de pesquisa adicionais';

  @override
  String get searchApiFirst => 'Tentar as APIs de pesquisa primeiro';

  @override
  String get managedSearch => 'Usar a pesquisa do gateway nas conversas';

  @override
  String get managedSearchHelp =>
      'Use este plano para pesquisas na web em tempo real nas conversas e no Codex. Contas fixadas e pesquisas em cache ou no índice mantêm a rota original.';

  @override
  String get codexWebRunKeep => 'Manter a configuração do perfil';

  @override
  String get codexWebRunLive => 'Pesquisa em tempo real';

  @override
  String get codexWebRunCached => 'Somente cache';

  @override
  String get codexWebRunHelp =>
      'A pesquisa começa desativada nos novos perfis. A pesquisa em tempo real usa o gateway. A pesquisa em cache requer um relay compatível.';

  @override
  String get searchApiOrderHelp =>
      'Se a primeira opção falhar, o gateway enviará a consulta à outra. Uma pesquisa concluída sem resultados encerra a consulta.';

  @override
  String get mcpOptionalKey => 'opcional';

  @override
  String get mcpKeySelection => 'Seleção de chaves de API';

  @override
  String get mcpRotateKeys => 'Alternar chaves';

  @override
  String get mcpOrderedKeys => 'Usar chaves em ordem';

  @override
  String get thinkingAuto => 'Automático';

  @override
  String get thinkingMinimal => 'Mínimo';

  @override
  String get thinkingLow => 'Baixo';

  @override
  String get thinkingMedium => 'Médio';

  @override
  String get thinkingHigh => 'Alto';

  @override
  String get thinkingExtraHigh => 'Muito alto';

  @override
  String get thinkingMax => 'Máximo';

  @override
  String get ompProfile => 'Perfil do Oh My Pi';

  @override
  String get advisorSettings => 'Configurações do consultor';

  @override
  String get advisorReview => 'Quando revisar';

  @override
  String get advisorWait => 'Revisões pendentes antes de aguardar';

  @override
  String get advisorWake => 'Gravidade mínima para retomar';

  @override
  String get inheritSetting => 'Usar o valor padrão';

  @override
  String get everyTurn => 'A cada turno';

  @override
  String get runEnd => 'Ao final da execução';

  @override
  String get allReviews => 'Aguardar todas as revisões';

  @override
  String get minorNote => 'Questão menor';

  @override
  String get concernNote => 'Motivo de preocupação';

  @override
  String get blockerNote => 'Problema impeditivo';

  @override
  String get memberPatterns => 'Padrões de modelos, um por linha';

  @override
  String get automaticDistillation => 'Extração automática de memórias';

  @override
  String get automaticDistillationHelp =>
      'Enquanto o gateway estiver em execução, o Crabforge envia mensagens do usuário de sessões inativas à rota de modelo selecionada. Revise as sugestões na biblioteca de memórias.';

  @override
  String get distillationEnabled => 'Ativada';

  @override
  String get distillationLookback => 'Período em dias';

  @override
  String get allSessions => 'Todas as sessões listadas';

  @override
  String get distillationRun => 'Ler agora';

  @override
  String distillationStarted(String date, String time) {
    return 'Última execução iniciada em $date às $time';
  }

  @override
  String distillationSummary(String attempted, String read, String proposed) {
    return 'Tentativas $attempted · Sessões lidas $read · Novas sugestões $proposed';
  }

  @override
  String get reviewMemoryCandidates => 'Revisar memórias sugeridas';

  @override
  String get pluginBundles => 'Biblioteca de plugins compartilhada';

  @override
  String get piProjectPackages => 'Pacotes de projeto do Pi';

  @override
  String get claudeProjectPackages => 'Plugins de projeto do Claude Code';

  @override
  String get codexProjectPackages => 'Plugins de projeto do Codex';

  @override
  String get antigravityProjectPackages => 'Plugins de projeto do Antigravity';

  @override
  String get workspacePluginConfirm =>
      'O cliente pode executar código do plugin revisado ao abrir este projeto confiável.';

  @override
  String get claudePackageConfirm =>
      'O Claude Code instalará o plugin revisado para este projeto. Ao abrir o projeto, o Claude Code pode executar os hooks do plugin.';

  @override
  String get piPackageConfirm =>
      'O Pi pode executar extensões de pacotes ao abrir um projeto confiável.';

  @override
  String get piExportAssignments => 'Exportar atribuições';

  @override
  String get piApplyAssignments => 'Aplicar atribuições';

  @override
  String get piAssignmentsTooLarge => 'O arquivo de atribuições excede 1 MiB.';

  @override
  String piPackageStatus(String status) {
    String _temp0 = intl.Intl.selectLogic(status, {
      'available': 'Disponível para atribuição',
      'applied': 'Atribuído',
      'pending': 'Pronto para sincronizar',
      'detached': 'Pacote removido da biblioteca',
      'conflict': 'Entrada existente mantida',
      'other': '',
    });
    return '$_temp0';
  }

  @override
  String get importPluginBundle => 'Importar pacote de plugin';

  @override
  String get previewPluginBundle => 'Visualizar pacote';

  @override
  String get pluginBundleSource => 'Pasta do plugin, manifesto ou URL Git';

  @override
  String get noPluginBundles => 'Nenhum pacote de plugin salvo.';

  @override
  String get otherPluginEntries => 'Outras entradas do manifesto';

  @override
  String get noBundleResources => 'Este arquivo não contém recursos.';

  @override
  String get copyBundleResource => 'Copiar para a biblioteca';

  @override
  String get bundleResourceCopied => 'Copiado para a biblioteca';

  @override
  String get openPluginArchive => 'Abrir arquivo TAR';

  @override
  String get exportPluginArchive => 'Exportar arquivo do plug-in';

  @override
  String get pluginArchiveSaved => 'Arquivo do plug-in salvo';

  @override
  String get pluginCatalog => 'Explorar plugins';

  @override
  String get noAvailablePlugins =>
      'Não há plugins disponíveis nestes catálogos.';

  @override
  String get exportPluginSettings => 'Exportar configurações de plugins';

  @override
  String get importPluginSettings => 'Importar configurações de plugins';

  @override
  String get claudePlugins => 'Plugins do Claude Code';

  @override
  String get pluginMarketplaces => 'Catálogos de plugins';

  @override
  String get addPluginMarketplace => 'Adicionar catálogo';

  @override
  String get pluginSource => 'Caminho ou URL do catálogo';

  @override
  String get installPlugin => 'Instalar plugin';

  @override
  String get nativePluginRegistry => 'Catálogo de plugins nativos';

  @override
  String get nativePluginOpenIndex => 'Abrir arquivo de registro';

  @override
  String get nativePluginSearch => 'Pesquisar plugins';

  @override
  String get nativePluginNoResults => 'Nenhum plugin encontrado';

  @override
  String get nativePluginUnavailable =>
      'Nenhum executável para esta plataforma';

  @override
  String get nativePluginDigest =>
      'SHA-256 da versão disponibilizada pelo desenvolvedor';

  @override
  String get nativePluginRuntime => 'Selecionar o ambiente de execução local';

  @override
  String get pluginLocalProfile =>
      'Permitir que o plugin use minha sessão atual da CLI';

  @override
  String get pluginVerifiedBundle =>
      'Verifiquei o pacote de lançamento. Usar o SHA-256 incluído.';

  @override
  String get pluginStandardBilling =>
      'A API padrão da Z.ai ou BigModel é cobrada à parte. Não use uma chave do Coding Plan.';

  @override
  String get pluginFreeModels =>
      'OpenCode CLI · apenas modelos de chat Zen gratuitos';

  @override
  String get nativePluginTrust =>
      'Este executável usará suas permissões de usuário. Verifique o desenvolvedor antes de instalar.';

  @override
  String get updatePlugin => 'Atualizar plugin';

  @override
  String get enablePlugin => 'Ativar plugin';

  @override
  String get disablePlugin => 'Desativar plugin';

  @override
  String get pluginEnabled => 'Ativado';

  @override
  String get noClaudePlugins =>
      'Nenhum plugin do Claude Code está instalado neste escopo.';

  @override
  String get shareGroup => 'Copiar grupo para compartilhar';

  @override
  String get groupCopied => 'Grupo copiado para a área de transferência';

  @override
  String get importGroup => 'Importar grupo';

  @override
  String get sharedGroupText => 'Texto do grupo compartilhado';

  @override
  String get replaceGroup => 'Substituir o grupo existente com o mesmo ID';

  @override
  String get missingMembers => 'Membros indisponíveis';

  @override
  String get replacedMembers => 'Membros substituídos';

  @override
  String routeSession(String id) {
    return 'Sessão $id';
  }

  @override
  String get enableGroup => 'Ativar grupo';

  @override
  String get disableGroup => 'Desativar grupo';

  @override
  String get listGroupModels =>
      'Mostrar os modelos do grupo nos catálogos dos clientes';

  @override
  String get copyGroup => 'Duplicar grupo';

  @override
  String get groupNote => 'Nota do grupo (opcional)';

  @override
  String get firstContentSeconds =>
      'Tempo limite para o primeiro conteúdo (segundos)';

  @override
  String get groupFirstContentHelp =>
      'Use 0 para herdar o valor ou -1 para aguardar o membro.';

  @override
  String get defaultFirstContentHelp =>
      'Padrão dos grupos de roteamento. Use 0 ou -1 para aguardar cada membro.';

  @override
  String get invalidFirstContent =>
      'Digite um número inteiro entre -1 e 2147483647.';

  @override
  String get groupPatienceSeconds => 'Prazo para novas tentativas (segundos)';

  @override
  String get groupPatienceHelp =>
      'Use 0 para herdar o prazo ou -1 para desativar novas tentativas.';

  @override
  String get groupRoutingRules => 'Regras de roteamento (JSON)';

  @override
  String get invalidGroupRoutingRules =>
      'Digite uma lista JSON de regras ou um objeto JSON com uma lista rules.';

  @override
  String get classifyTimeoutSeconds =>
      'Tempo limite do classificador (segundos)';

  @override
  String get classifyTimeoutHelp =>
      'Use de 1 a 60 segundos ou 0 para o padrão de 15 segundos.';

  @override
  String get defaultGroupPatienceHelp =>
      'Use 0 para 60 segundos ou -1 para desativar novas tentativas.';

  @override
  String get invalidGroupPatience => 'Digite um número inteiro entre -1 e 240.';

  @override
  String get enableMember => 'Ativar membro';

  @override
  String get disableMember => 'Desativar membro';

  @override
  String get manualRouting => 'Seleção manual';

  @override
  String get selectMember => 'Selecionar este membro';

  @override
  String get providerCatalogs => 'IDs de catálogo do models.dev (opcional)';

  @override
  String get anthropicAuthHeader => 'Cabeçalho da chave de API da Anthropic';

  @override
  String get deepseekNativeFetch =>
      'Permitir que o DeepSeek Flash abra páginas durante pesquisas na web';

  @override
  String get providerSearches =>
      'Este provedor oferece pesquisa na web via Messages ou Responses';

  @override
  String get automaticAuthHeader => 'Automático';

  @override
  String get autoGroups => 'Agrupar modelos equivalentes de vários provedores';

  @override
  String get restoreGroup => 'Restaurar grupo';

  @override
  String get vertexProject => 'Configurações do projeto do Vertex AI';

  @override
  String get cloudProjectId => 'ID do projeto do Google Cloud';

  @override
  String get vertexLocation => 'Região do Vertex AI';

  @override
  String get googleCredentials => 'Arquivo ADC (opcional)';

  @override
  String get impersonateAccount => 'Conta de serviço a representar (opcional)';

  @override
  String get models => 'Modelos';

  @override
  String get modelCopied => 'ID do modelo copiado';

  @override
  String get noModelsFound => 'Nenhum modelo correspondente';

  @override
  String get routingStrategy => 'Estratégia de encaminhamento';

  @override
  String get listedOrder => 'Ordem da lista';

  @override
  String get weightedOrder => 'Rotação ponderada';

  @override
  String get quotaSoonest => 'Renovação de cota mais próxima';

  @override
  String get quotaLeastUsed => 'Menor uso primeiro';

  @override
  String get quotaPace => 'Cota semanal restante por hora';

  @override
  String get quotaPaceDrain => 'Usar a cota próxima do vencimento por conta';

  @override
  String get routeReceiving => 'Recebendo resposta';

  @override
  String get routeFirstToken => 'Primeiro token';

  @override
  String get routeQueued => 'Tempo na fila';

  @override
  String get routeTierAsked => 'Nível solicitado';

  @override
  String get routeTierSent => 'Nível enviado';

  @override
  String get sentModel => 'Modelo enviado ao provedor';

  @override
  String get listedModelId => 'ID do modelo no catálogo';

  @override
  String get modelApi => 'API do provedor';

  @override
  String get modelSpeed => 'Nível de serviço';

  @override
  String get inheritTier => 'Herdar nível de serviço';

  @override
  String get offerFast => 'Oferecer Fast aos clientes';

  @override
  String get offerFastHelp =>
      'Para provedores que aceitam Fast, mas não o indicam no catálogo. O nível padrão é mantido.';

  @override
  String get clientSpeeds => 'Nível por cliente';

  @override
  String get memberSpeeds => 'Nível por membro';

  @override
  String get tierUnavailable => 'Indisponível nesta API';

  @override
  String get listedModelIdHelp =>
      'Clientes e grupos de roteamento usam este ID. Limpe o campo para restaurar o ID original do provedor.';

  @override
  String get sentModelHelp =>
      'Use * para o ID do modelo no catálogo. Deixe o campo em branco para herdar o padrão. Aplica-se a Chat, Responses e Messages, incluindo a contagem de tokens.';

  @override
  String get usageCredits => 'Créditos consumidos';

  @override
  String get usageWebSearches => 'Pesquisas na Web';

  @override
  String get usagePageReads => 'Páginas lidas';

  @override
  String get creditRate => 'Créditos por solicitação';

  @override
  String get routeTierServed => 'Nível informado';

  @override
  String get routeUpstreamStop => 'Motivo da parada no provedor';

  @override
  String get routeCheap => 'Menor preço configurado';

  @override
  String get keyRoutingFollow => 'Usar estratégia do grupo';

  @override
  String get quotaDrain => 'Esgotar a cota de cada conta em ordem';

  @override
  String get routeFree => 'Modelos gratuitos, depois ordem da lista';

  @override
  String get routeExpiring =>
      'Cota gratuita perto de expirar, depois próxima renovação';

  @override
  String get routeFreeCheap =>
      'Cota gratuita perto de expirar, depois menor preço';

  @override
  String get routeSmall => 'Menor contexto suficiente';

  @override
  String get routeFast => 'Transmissões recentes mais rápidas';

  @override
  String get accountFirst => 'Mover para o início da lista de contas';

  @override
  String get accountCap => 'Uso máximo da cota';

  @override
  String get accountExcluded => 'IDs de modelos excluídos, um por linha';

  @override
  String get accountPool => 'Configurações de todas as contas do plugin';

  @override
  String get accountAffinity => 'Afinidade da sessão';

  @override
  String get accountPrefer => 'Preferir a última conta';

  @override
  String get accountSession => 'Distribuir novas sessões';

  @override
  String get accountStrict => 'Manter a conta ou retornar um erro';

  @override
  String get reportedTokens => 'Tokens informados';

  @override
  String get modelProfiles => 'Perfis de modelos dos clientes';

  @override
  String get syncProfiles => 'Sincronizar perfis de modelos';

  @override
  String get syncProviders => 'Sincronizar provedores';

  @override
  String get syncProvidersHelp =>
      'Sincronize os endereços de API HTTPS e os catálogos de modelos. Novos provedores começam desativados. Chaves e logins permanecem neste dispositivo. Alterações de endereço e exclusões em outro dispositivo não afetam o provedor local.';

  @override
  String get syncProvidersSkipped =>
      'Provedores locais, incompatíveis ou removidos de um dispositivo foram ignorados';

  @override
  String get syncSettings => 'Sincronizar configurações do gateway';

  @override
  String get syncAgents => 'Sincronizar modelos atuais';

  @override
  String get syncAgentsHelp =>
      'Sincronize o modelo e o nível de raciocínio compatível dos clientes conectados. Revise as alterações antes de aplicar. Contas e listas de modelos salvas são gerenciadas separadamente.';

  @override
  String get syncAgentsSkipped =>
      'Clientes com seleções privadas ou indisponíveis foram ignorados';

  @override
  String get syncAgentFiles => 'Sincronizar preferências dos clientes';

  @override
  String get syncAgentFilesHelp =>
      'Combine as preferências compatíveis nas configurações existentes do Claude Code, Codex e Pi. Revise as alterações nas permissões e no isolamento antes de aplicá-las. A sincronização agendada ignora essas alterações. Contas e modelos permanecem no dispositivo.';

  @override
  String get syncAgentFilesSkipped => 'Arquivos e preferências ignorados';

  @override
  String get geminiGatewayHelp =>
      'Salve este modelo para agent gemini --saved. O gateway usa um perfil separado da Gemini CLI e preserva suas configurações de login do Google.';

  @override
  String get agyGatewayHelp =>
      'Salve este modelo para agent agy --saved. Execute agent agy sem opções para usar sua conta do Google. As configurações da Antigravity CLI permanecem neste dispositivo.';

  @override
  String get agySubagent => 'Modelo dos subagentes';

  @override
  String get agyFastTools => 'Ferramentas em lote';

  @override
  String get agyFastToolsHelp =>
      'Para projetos confiáveis. O Antigravity CLI e o aplicativo para computador podem pesquisar, ler e editar arquivos, executar comandos e adicionar um resumo do projeto às novas sessões. Reinicie o Antigravity após a alteração.';

  @override
  String get agyRequestedModel => 'Usar o modelo solicitado pelo agy';

  @override
  String get agySubagentHelp =>
      'Redireciona solicitações de modelos Gemini integrados feitas por subagentes, agentes do enxame e pela sessão principal. Se a rota estiver indisponível ou a chave não tiver acesso, o gateway manterá o modelo solicitado.';

  @override
  String get syncSettingsHelp =>
      'Sincronize os tempos limite de roteamento, os modelos de mídia e as preferências de pesquisa. As credenciais, o acesso à rede e as configurações de privacidade permanecem neste dispositivo.';

  @override
  String get searchFallbacks => 'Provedores e modelos de pesquisa alternativos';

  @override
  String get modelProfileName => 'Nome do perfil';

  @override
  String get modelProfileHelp =>
      'Escolha uma lista por cliente. O primeiro modelo será o padrão quando possível. Aplicar o perfil atualiza a configuração dos clientes selecionados.';

  @override
  String get applyModelProfile => 'Aplicar perfil';

  @override
  String get tokenInput => 'Entrada';

  @override
  String get tokenOutput => 'Saída';

  @override
  String get tokenCache => 'Leitura / gravação em cache';

  @override
  String get tokenRates => 'USD por milhão de tokens';

  @override
  String get modelLimits => 'Configurações do modelo';

  @override
  String get contextWindow => 'Janela de contexto';

  @override
  String get outputLimit => 'Máximo de tokens de saída';

  @override
  String get limitHelp =>
      'Informe uma quantidade como 128k ou 1m. Limpe o campo para herdar o valor padrão.';

  @override
  String get invalidLimit => 'Informe de 1 a 4.294.967.295 tokens.';

  @override
  String get usageAlias => 'Alias de uso';

  @override
  String get usageAliasHelp =>
      'Agrupa o uso sob este ID de modelo em cada provedor. Cada solicitação mantém seu preço. Limpe o campo para remover o alias.';

  @override
  String get largestWindow => 'Maior janela dos membros';

  @override
  String get smallestWindow => 'Menor janela dos membros';

  @override
  String get fixedWindow => 'Janela personalizada';

  @override
  String get compactAt => 'Compactar ao atingir (tokens)';

  @override
  String get longConversations => 'Conversas longas';

  @override
  String get compactHelp =>
      'Os limites de modelos, provedores e grupos têm prioridade. Com a política automática compartilhada, o Grok Build usa o próprio padrão. Reaplique os perfis para atualizar os arquivos.';

  @override
  String get compactPolicy => 'Política de compactação';

  @override
  String get sharedPolicy => 'Política comum';

  @override
  String get compactPercent => 'Janela usada antes de compactar (%)';

  @override
  String get percentRange => 'Insira um número inteiro de 1 a 100.';

  @override
  String get defaultWindow => 'Janela padrão do catálogo';

  @override
  String get fullWindow => 'Janela máxima disponível';

  @override
  String get clientWindows => 'Janelas de contexto por cliente';

  @override
  String get clientWindowsHelp =>
      'Defina a janela exibida em cada cliente. Limpe o campo para herdar o padrão. Reaplique os perfis para atualizar os arquivos.';

  @override
  String get catalogRates => 'Preços de catálogo';

  @override
  String get otelExport => 'Exportação OTLP';

  @override
  String get gatewayKeys => 'Chaves do gateway';

  @override
  String get keyAdd => 'Adicionar chave';

  @override
  String get keyGroups => 'Grupos de contas';

  @override
  String get keyGroupExport => 'Exportar backup criptografado';

  @override
  String get keyGroupImport => 'Importar backup criptografado';

  @override
  String get keyGroupSync => 'Sincronizar grupos de contas';

  @override
  String get keyGroupLocal => 'Alterações neste dispositivo';

  @override
  String get keyGroupRemote => 'Alterações no armazenamento remoto';

  @override
  String get keyGroupUnchanged => 'Sem alterações';

  @override
  String routeServedModel(String model) {
    return 'Modelo informado $model';
  }

  @override
  String get keyAddGroup => 'Adicionar grupo de contas';

  @override
  String get keyShareQuotas => 'Permitir consultas locais de cota';

  @override
  String get keyShareMemory =>
      'Permitir leitura e gravação na memória compartilhada via MCP';

  @override
  String get keyChatOnly => 'Listar apenas modelos de chat';

  @override
  String get shareLan => 'Compartilhar na rede local';

  @override
  String get keyAdmin => 'Administração do gateway';

  @override
  String get keyAdminLocal => 'Apenas este computador';

  @override
  String get keyAdminAny => 'Este computador e a rede compartilhada';

  @override
  String get keyAdminHelp =>
      'Administradores podem emitir chaves, alterar orçamentos e editar grupos de roteamento e de contas.';

  @override
  String get keyReadOnly => 'Somente leitura';

  @override
  String get keyReadOnlyHelp =>
      'Permite apenas consultar o uso, os limites, as cotas e as atividades autorizadas. A ativação remove as permissões de administração e emissão de chaves.';

  @override
  String get keyFollow => 'Usar configurações do gateway';

  @override
  String get keyServiceTier => 'Nível de serviço da OpenAI';

  @override
  String get keyTierFollow => 'Usar o nível solicitado';

  @override
  String get keyTierStandard => 'Padrão';

  @override
  String get keyAliases => 'Apelidos de modelos';

  @override
  String get keyAliasesHelp =>
      'Dê um nome a um modelo ou grupo para esta chave. As permissões e os orçamentos continuam valendo para o destino original.';

  @override
  String get keyAliasAdd => 'Escolher um modelo ou grupo';

  @override
  String get keyAliasName => 'Nome exibido no cliente';

  @override
  String get keyAliasInvalid =>
      'Escolha um destino permitido e um nome exclusivo de até 120 bytes, sem espaços ou padrões.';

  @override
  String get keyConcurrency => 'Solicitações simultâneas';

  @override
  String get providerLimits => 'Limites de solicitações';

  @override
  String get providerLimitsHelp =>
      'Cada conta ou chave de API compartilha seus limites entre todos os modelos. Campos em branco usam os padrões do plugin, se houver. Digite 0 para remover um limite.';

  @override
  String get providerRpm => 'Solicitações por minuto';

  @override
  String get providerActiveAccounts => 'Contas simultâneas';

  @override
  String get providerQueueSize => 'Solicitações na fila';

  @override
  String get providerQueueWait => 'Espera máxima (s)';

  @override
  String get providerOverridesHelp =>
      'Defina solicitações simultâneas por conta ou chave. Deixe em branco para herdar o limite do provedor ou digite 0 para removê-lo.';

  @override
  String get keyConcurrencyHelp =>
      'Digite de 1 a 1.000 ou deixe em branco para não limitar. As demais solicitações aguardam em ordem até o fim de uma resposta.';

  @override
  String get keySessions => 'Conversas ativas';

  @override
  String get keySessionsHelp =>
      'Digite de 1 a 1.000 ou deixe em branco para não limitar. Ao atingir o limite, as conversas atuais podem continuar. Após 30 minutos de inatividade, a vaga é liberada.';

  @override
  String get keyTemporary => 'Chave temporária';

  @override
  String get keyMinutes => 'Validade em minutos (1–43.200)';

  @override
  String get keyExpiry => 'Expira em';

  @override
  String get keyParent => 'Chave emissora';

  @override
  String get keyIssuer => 'Permitir a emissão de chaves temporárias';

  @override
  String get keyIssuerHelp =>
      'As chaves temporárias herdam as permissões e compartilham os orçamentos da chave emissora. Limites adicionais se aplicam a cada chave individualmente.';

  @override
  String get shareLanHelp =>
      'Escutar via HTTP em todas as interfaces. Clientes remotos precisam de uma chave de gateway nomeada.';

  @override
  String get allowedIps =>
      'IPs ou faixas CIDR permitidos, um por linha (vazio permite todos)';

  @override
  String get keyExclude => 'Excluir a próxima seleção';

  @override
  String get keyNoModels => 'Bloquear todos os modelos';

  @override
  String get keyNoMcp => 'Bloquear todos os servidores MCP';

  @override
  String get mcpRouterHelp =>
      'Clientes autenticados podem usar ferramentas e executar comandos locais. Limite o acesso por chave. Ao salvar, os projetos compatíveis são atualizados. O roteamento exige uma porta fixa.';

  @override
  String get keyLimits => 'Limites de uso';

  @override
  String get keyResetLimit => 'Zerar uso';

  @override
  String get keyAddLimit => 'Adicionar limite';

  @override
  String keyReserved(String amount) {
    return 'Reserva de $amount';
  }

  @override
  String get keyAccountWindow => 'Período de cota da conta';

  @override
  String get keyCustom => 'Chave de cliente existente (opcional)';

  @override
  String get keyCustomHelp =>
      'Deixe em branco para gerar uma chave. Use de 8 a 256 caracteres ASCII imprimíveis sem espaços nem o prefixo sk-forge-.';

  @override
  String get keyCountCache => 'Contar leituras de cache';

  @override
  String get keyPeriodHelp =>
      'Escolha um período ou insira horas (5h) ou dias (10d). Limite os tokens, o custo ou ambos. Todos os limites ativos se aplicam.';

  @override
  String get keyRename => 'Renomear';

  @override
  String get rotateKey => 'Trocar chave';

  @override
  String get rotateKeyHelp =>
      'A chave atual deixará de funcionar para novas solicitações.';

  @override
  String get keyAccounts => 'Contas permitidas';

  @override
  String get keyAll => 'Sem restrições';

  @override
  String get keyOnce => 'Copie a chave agora. Ela só será mostrada uma vez.';

  @override
  String get keyScopeHelp =>
      'Uma lista vazia permite tudo. Um grupo concede acesso por meio desse grupo. As restrições de conta também se aplicam às rotas alternativas.';

  @override
  String get otelHelp =>
      'Enviar duração, IDs de modelo e provedor, tipo de cliente, status, tokens e custos estimados ao coletor. Mensagens, respostas, IDs de sessão e nomes de conta ficam no dispositivo.';

  @override
  String get otelEndpoint => 'URL base do coletor';

  @override
  String get otelInvalid =>
      'Use um URL HTTP ou HTTPS sem credenciais, consulta ou fragmento.';

  @override
  String get otelMetrics => 'Exportar histogramas de latência e tokens';

  @override
  String get otelFailures => 'Exportações OTLP incompletas';

  @override
  String get cacheReadPrice => 'Leitura do cache';

  @override
  String get cacheWritePrice => 'Gravação no cache';

  @override
  String get cacheWriteHour => 'Gravação no cache (1 hora)';

  @override
  String get contextRate => 'Preço de contexto longo';

  @override
  String get contextAbove => 'Tokens de entrada acima de';

  @override
  String get invalidPriceThreshold =>
      'Insira um inteiro positivo que não esteja em uso em outra faixa.';

  @override
  String get priceStart => 'Início';

  @override
  String get priceEnd => 'Fim';

  @override
  String get priceMultiplier => 'Multiplicador de preço';

  @override
  String get priceWindow => 'Faixa de preço (UTC)';

  @override
  String get priceWindowHelp =>
      'A primeira faixa aplicável multiplica a tarifa do provedor. Deixe dias ou modelos em branco para incluir todos. Faixas que passam da meia-noite usam o dia de início.';

  @override
  String get tokenReasoning => 'Raciocínio';

  @override
  String get estimatedCost => 'Custo estimado';

  @override
  String get usageBreakdown => 'Detalhes de uso';

  @override
  String get bySession => 'Por sessão';

  @override
  String get byAccount => 'Por provedor e conta';

  @override
  String get byModel => 'Por modelo';

  @override
  String get contextUsed => 'Contexto utilizado';

  @override
  String get affinityDefault => 'Usar configurações do provedor';

  @override
  String get affinityTurn => 'Manter a rota por um turno';

  @override
  String get affinityStrict => 'Manter a rota ou retornar um erro';

  @override
  String get usageHistory => 'Histórico de uso local';

  @override
  String get syncUsage => 'Sincronizar uso';

  @override
  String get syncUsageHelp =>
      'Ative primeiro o histórico local. O WebDAV ou S3 mantém arquivos diários criptografados por 90 dias. São compartilhados provedores de API, modelos, nomes dos clientes, horários, estados, contagens de tokens, custos e cotas. Assinaturas pessoais, instruções, chaves e sessões ficam neste dispositivo.';

  @override
  String get sharedUsage => 'Uso em todos os dispositivos';

  @override
  String get byDevice => 'Por dispositivo';

  @override
  String get thisDevice => 'Este dispositivo';

  @override
  String get quotaHistory => 'Histórico de cotas';

  @override
  String get noQuotaHistory => 'Nenhuma leitura de cota nos últimos 45 dias.';

  @override
  String get usageHistoryHelp =>
      'Armazena metadados e contagens de tokens por 30 dias. Salva apenas o hash dos IDs de sessão.';

  @override
  String usageDays(int days) {
    return 'Últimos $days dias';
  }

  @override
  String usageCounts(int requests, int retried, int failed, int cancelled) {
    return '$requests solicitações · $retried recuperadas após nova tentativa · $failed falhas · $cancelled canceladas';
  }

  @override
  String get usageIncomplete => 'Registros ausentes ou ilegíveis';

  @override
  String get usageOther => 'Outras entradas';

  @override
  String routeBodyError(String kind) {
    String _temp0 = intl.Intl.selectLogic(kind, {
      'cancelled': 'Resposta cancelada',
      'incomplete': 'Resposta incompleta',
      'other': 'Falha na resposta',
    });
    return '$_temp0';
  }

  @override
  String get byProviderKey => 'Por chave do provedor';

  @override
  String get byDay => 'Por dia';

  @override
  String get restoreRedactions =>
      'Restaurar valores ocultos nas respostas e nos argumentos das ferramentas';

  @override
  String get memberWeight => 'Peso do membro';

  @override
  String get invalidWeight => 'Insira um inteiro entre 1 e 1000.';

  @override
  String get providers => 'Provedores';

  @override
  String get routes => 'Rotas';

  @override
  String get groups => 'Grupos de rotas';

  @override
  String get gateway => 'Gateway';

  @override
  String get language => 'Idioma';

  @override
  String get systemLanguage => 'Idioma do sistema';

  @override
  String confirmRemove(String value) {
    return 'Remover $value?';
  }

  @override
  String get cancel => 'Cancelar';

  @override
  String get remove => 'Remover';

  @override
  String get save => 'Salvar';

  @override
  String get webLogin => 'Login na web';

  @override
  String get webSignOut => 'Sair';

  @override
  String get webSwitchAccount => 'Trocar de conta';

  @override
  String get loginHelp => 'Entre no Chrome e depois verifique o login aqui.';

  @override
  String get doubaoLoginHelp =>
      'Entre no Doubao pelo Chrome e verifique o login aqui. A sessão do Chrome continuará aberta em segundo plano.';

  @override
  String get doubaoLoginVerified =>
      'Login no Doubao verificado. A sessão do Chrome está em execução em segundo plano.';

  @override
  String get closeLogin => 'Verificar login';

  @override
  String get webLoginVerified => 'Login na web verificado';

  @override
  String webLoginCatalogWarning(String reason) {
    return 'Login verificado. Não foi possível atualizar os modelos: $reason';
  }

  @override
  String get chatgptSubscription => 'Assinatura do ChatGPT · Codex';

  @override
  String get chatgptSubscriptionHelp =>
      'Inicie sessão no Codex para usar o ChatGPT neste dispositivo. As chaves com nome não têm acesso à conta.';

  @override
  String get chatgptConnect => 'Conectar o ChatGPT';

  @override
  String get codexLocalFound => 'Sessão do ChatGPT detetada no Codex';

  @override
  String get codexLocalAdd => 'Adicionar subscrição existente';

  @override
  String get codexLocalLinked => 'Ligado ao Codex local';

  @override
  String get codexLocalHelp =>
      'Só o proprietário local pode usar a quota do ChatGPT do Codex. Desligar mantém a sessão do Codex aberta.';

  @override
  String get codexLocalUnavailable =>
      'A conta associada mudou ou a sessão terminou. Volte a iniciar sessão no Codex ou desligue para adicionar a conta atual.';

  @override
  String get codexLocalMissing =>
      'Nenhuma sessão do ChatGPT detetada. Inicie sessão no Codex e atualize ou inicie sessão aqui em separado.';

  @override
  String get codexLocalCheckFailed =>
      'Não foi possível verificar a sessão do Codex. Atualize ou inicie sessão aqui em separado.';

  @override
  String get chatgptConnected =>
      'Está configurado um perfil local do Codex. Atualize a lista de modelos para verificar o acesso.';

  @override
  String get chatgptDeviceHelp =>
      'Abra o endereço de verificação em um dispositivo confiável e digite este código de uso único. O Crabforge detectará o login.';

  @override
  String get chatgptBrowserHelp =>
      'Conclua o login no site da OpenAI. O Crabforge detectará o login automaticamente.';

  @override
  String get chatgptUseDeviceCode => 'Usar código do dispositivo';

  @override
  String get chatgptOpenVerification => 'Entrar na OpenAI';

  @override
  String get antigravitySubscriptionHelp =>
      'Use a sua conta Google na CLI oficial. Para usar modelos do gateway, selecione Antigravity CLI na configuração rápida.';

  @override
  String get agyDisconnectProfile => 'Terminar sessão no perfil anterior';

  @override
  String get planConsole => 'Abrir console da assinatura';

  @override
  String get chatgptCopyUrl => 'Copiar endereço de verificação';

  @override
  String get chatgptCopyCode => 'Copiar código do dispositivo';

  @override
  String get chatgptDisconnect => 'Sair';

  @override
  String get mcpAddExecutable => 'Adicionar executável nativo';

  @override
  String get duplicateGroup => 'Este ID de grupo já existe.';

  @override
  String get addProvider => 'Adicionar provedor';

  @override
  String get newGroup => 'Novo grupo';

  @override
  String get routingTemplates => 'Modelos de roteamento';

  @override
  String get templateHelp =>
      'O grupo acompanha o catálogo até que você edite os membros, a estratégia, as regras ou o classificador.';

  @override
  String get templateName => 'Nome do grupo (opcional)';

  @override
  String get templateClassifier => 'Classificador';

  @override
  String get templateSmart => 'Escolher pela complexidade da tarefa';

  @override
  String get templateThrifty =>
      'Priorizar o menor custo e mudar se for preciso mais raciocínio';

  @override
  String get templateSteady => 'Trocar de provedor em caso de falha';

  @override
  String get templatePlan => 'Priorizar assinaturas e planos de tokens';

  @override
  String get templateFast => 'Tentar primeiro o provedor mais rápido';

  @override
  String get templateEven => 'Alternar provedores do mesmo modelo';

  @override
  String get templateNeedsProviders =>
      'Adicione modelos de chat de pelo menos dois provedores.';

  @override
  String get templateNeedsCheap => 'Adicione um modelo de chat mais barato.';

  @override
  String get templateNeedsPlan =>
      'Adicione uma assinatura ou um plano de tokens.';

  @override
  String get templateNeedsClassifier =>
      'Adicione um modelo compatível com classificação.';

  @override
  String get stopToEdit => 'Pare o gateway para editar a configuração.';

  @override
  String get reload => 'Recarregar';

  @override
  String get reloadConfig => 'Recarregar configuração';

  @override
  String providerCount(int count) {
    return 'Provedores: $count';
  }

  @override
  String presetCount(int count) {
    return 'Escolha entre $count predefinições de API ou insira uma URL base.';
  }

  @override
  String get providerHelp =>
      'Adicione uma URL de origem e um ID de modelo para aceitar solicitações.';

  @override
  String get providerPresets => 'Provedores de API';

  @override
  String get searchProviders => 'Pesquisar provedores configurados';

  @override
  String get noMatchingProviders => 'Nenhum provedor corresponde à pesquisa.';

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
    return 'Rotear solicitações por $id';
  }

  @override
  String get webVerifiedStatus => 'Login verificado';

  @override
  String get removeProvider => 'Remover provedor';

  @override
  String get webProviders => 'Proxy do navegador';

  @override
  String get directApi => 'Acesso direto por API';

  @override
  String get directApiHelp =>
      'Use a API publicada pelo provedor para o tráfego habitual do gateway. As credenciais da API e a cobrança são gerenciadas separadamente da conta web.';

  @override
  String get webHelp =>
      'Instale o Chrome e uma versão compatível do ChromeDriver. Adicione um site, verifique o login e copie a URL base e a chave no gateway.';

  @override
  String get webPendingAuthorization =>
      'A integração das versões web de Doubao, Qwen e Tencent Yuanbao exige autorização dos respectivos provedores.';

  @override
  String get doubaoBrand => 'Doubao';

  @override
  String get qwenBrand => 'Qwen';

  @override
  String get yuanbaoBrand => 'Tencent Yuanbao';

  @override
  String openOfficialWebSite(String site) {
    return 'Abrir o site de $site';
  }

  @override
  String get webApiBase => 'URL base do proxy do navegador';

  @override
  String get copyWebApiBase => 'Copiar URL base do proxy do navegador';

  @override
  String get importOfflineModel => 'Importar modelo GGUF';

  @override
  String get localAgent => 'Agente local';

  @override
  String get localAgentSetup =>
      'Escolha as habilidades ou uma pasta que o agente poderá ler nesta sessão.';

  @override
  String get localAgentFolder => 'Escolher pasta somente para leitura';

  @override
  String get localAgentSkillLabel => 'Habilidades';

  @override
  String get localAgentBegin => 'Iniciar sessão';

  @override
  String get localAgentReset => 'Nova sessão';

  @override
  String get localAgentPrompt => 'Enviar uma mensagem ao agente local';

  @override
  String get localAgentWebModel => 'Modelo de consulta na web';

  @override
  String get localAgentWebPrimaryHelp =>
      'Este site pode receber a conversa e os resultados dos arquivos e habilidades que você permitir abaixo.';

  @override
  String get localAgentWebOff => 'Desativado';

  @override
  String get localAgentWebHelp =>
      'Comece a mensagem com /web para enviar apenas essa pergunta ao site selecionado.';

  @override
  String get localAgentWebHint => '/web sua pergunta';

  @override
  String get agentReview => 'Revisão web';

  @override
  String get agentReviewGoal => 'Objetivo da revisão';

  @override
  String get agentReviewExcerpt => 'Trecho de código';

  @override
  String get agentReviewFormat => 'Formato da resposta (opcional)';

  @override
  String get agentReviewPrivacy =>
      'Confira a prévia com os dados ocultados antes de copiá-la e enviá-la pelo navegador. As credenciais não são lidas.';

  @override
  String get agentReviewCopy => 'Copiar solicitação';

  @override
  String get agentReviewReply => 'Colar resposta da web';

  @override
  String get agentReviewImport => 'Importar e continuar';

  @override
  String get agentReviewSkip => 'Pular revisão web';

  @override
  String get agentReviewDiscard => 'Descartar revisão';

  @override
  String get agentReviewPause => 'Pausar';

  @override
  String get agentReviewResume => 'Tentar modelo de novo';

  @override
  String get agentReviewSaved =>
      'Resposta salva localmente. Outra tentativa pode gerar nova cobrança.';

  @override
  String get agentReviewContext =>
      'Criptografia local. Ao continuar, o modelo escolhido recebe a solicitação e o contexto da sessão.';

  @override
  String get localAgentSend => 'Enviar';

  @override
  String get localAgentStop => 'Interromper resposta';

  @override
  String get localAgentOutputLimit => 'O modelo atingiu o limite de saída.';

  @override
  String get localAgentYou => 'Você';

  @override
  String get localAgentClose => 'Encerrar sessão';

  @override
  String get offlineModelId => 'ID do modelo';

  @override
  String webSite(String value) {
    return '$value web';
  }

  @override
  String get groupNeedsProvider =>
      'Adicione um provedor e um modelo antes de criar um grupo de rotas.';

  @override
  String get groupHelp =>
      'Adicione membros por prioridade. Em caso de limite de uso ou falha do servidor, o gateway tenta o próximo.';

  @override
  String get removeGroup => 'Remover grupo';

  @override
  String recentAttempts(int count) {
    return 'Tentativas recentes de conexão: $count';
  }

  @override
  String get historyLimit => 'Processo atual · últimas 128 tentativas';

  @override
  String get routeAwaiting => 'Aguardando o provedor';

  @override
  String get routeCancelled => 'Cancelada antes da resposta';

  @override
  String get routeUnknownClient => 'Cliente desconhecido';

  @override
  String routeElapsed(int milliseconds) {
    return '$milliseconds ms';
  }

  @override
  String get waiting => 'Aguardando uma solicitação do cliente.';

  @override
  String get historyHelp => 'Inicie o gateway para ver o histórico.';

  @override
  String get running => 'Gateway em execução';

  @override
  String get stopped => 'Gateway parado';

  @override
  String get stop => 'Parar gateway';

  @override
  String get start => 'Iniciar gateway';

  @override
  String get keyCopied => 'Chave do gateway copiada';

  @override
  String get copyKey => 'Copiar chave do cliente';

  @override
  String get networkSettings => 'Configurações de rede';

  @override
  String get browserOrigins =>
      'Origens de navegador permitidas (uma por linha)';

  @override
  String get localPeer => 'ID do par local';

  @override
  String get copyPeer => 'Copiar ID do par';

  @override
  String get peerCopied => 'ID do par copiado';

  @override
  String get listenAddress => 'Endereço de escuta';

  @override
  String get disabled => 'Desativado';

  @override
  String get trustedPeers => 'Pares confiáveis';

  @override
  String get clients => 'Conexões de clientes';

  @override
  String get clientPicker => 'Cliente';

  @override
  String get clientAddressPending =>
      'Inicie o gateway para obter o endereço deste cliente.';

  @override
  String get clientSettings => 'Configurações do cliente';

  @override
  String get clientResources => 'Recursos locais';

  @override
  String get supportedClients => 'Perfis de cliente';

  @override
  String get noProviderModels => 'Nenhum modelo configurado';

  @override
  String get noMatchingAttempts =>
      'Nenhuma solicitação corresponde à pesquisa.';

  @override
  String get routeRequests => 'Solicitações registradas';

  @override
  String get routeInProgress => 'Em andamento';

  @override
  String get routeAdditionalAttempts => 'Tentativas adicionais';

  @override
  String get routeFailedRequests => 'Solicitações com falha';

  @override
  String get agentRoot => 'URL raiz da API do agente';

  @override
  String get copyRoot => 'Copiar URL raiz';

  @override
  String get rootCopied => 'URL raiz copiada';

  @override
  String get agentHelp =>
      'Acrescente /v1 para clientes Chat Completions e Responses. O histórico mostra o agente selecionado.';

  @override
  String get tunnel => 'Túnel para o gateway remoto';

  @override
  String get disconnected => 'Desconectado';

  @override
  String get connect => 'Conectar';

  @override
  String get disconnect => 'Desconectar';

  @override
  String get apiBase => 'URL base da API';

  @override
  String get copyBase => 'Copiar URL base';

  @override
  String get baseCopied => 'URL base da API copiada';

  @override
  String get changed => 'A configuração mudou. Carregue os modelos novamente.';

  @override
  String get catalogRefreshInterval =>
      'Intervalo de atualização do catálogo de modelos';

  @override
  String get catalogAutoInclude =>
      'Incluir automaticamente os modelos que correspondam a estas regras';

  @override
  String modelsRead(int count) {
    return 'Modelos encontrados: $count. Edite a lista antes de salvar.';
  }

  @override
  String get presetLoaded =>
      'Modelos predefinidos carregados. Ajuste a lista à sua conta.';

  @override
  String get editProvider => 'Editar provedor';

  @override
  String get searchPresets => 'Buscar predefinições por nome';

  @override
  String get providerId => 'ID do provedor';

  @override
  String get renameProvider => 'Renomear provedor';

  @override
  String get keyEnv => 'Variável de ambiente da chave da API';

  @override
  String get keyHint => 'Opcional para serviços locais ou Bedrock com AWS IAM';

  @override
  String get resourceRoot => 'URL raiz do recurso';

  @override
  String get modelIds => 'IDs dos modelos de origem, um por linha';

  @override
  String get providerFallback =>
      'Modelos ou grupos de reserva, em ordem, um por linha';

  @override
  String get allowProviderFallback =>
      'Aceitar solicitações de reserva de outros provedores';

  @override
  String protocolBase(String value) {
    return 'URL base de $value';
  }

  @override
  String get catalogUrl => 'URL do catálogo de modelos (opcional)';

  @override
  String get catalogHint => 'Deixe em branco para usar o catálogo padrão';

  @override
  String get readingModels => 'Carregando modelos';

  @override
  String get readModels => 'Carregar catálogo de modelos';

  @override
  String get requiredField => 'Este campo é obrigatório.';

  @override
  String get createGroup => 'Criar grupo de rotas';

  @override
  String get editGroup => 'Editar grupo de rotas';

  @override
  String get groupId => 'ID do grupo de rotas';

  @override
  String get raisePriority => 'Aumentar prioridade';

  @override
  String get removeMember => 'Remover membro';

  @override
  String get addCandidate => 'Adicionar modelo candidato';

  @override
  String get connectRemote => 'Conectar a um gateway remoto';

  @override
  String get remoteQuic => 'Endereço QUIC remoto (com /p2p/PeerID)';

  @override
  String get localTunnel => 'Endereço de escuta local do túnel';

  @override
  String get tunnelHelp =>
      'Autorize este ID de par no gateway remoto. Os clientes do túnel local usam a chave remota.';

  @override
  String get loopback => 'Endereço de loopback HTTP';

  @override
  String get peerListen => 'Endereço de escuta P2P (vazio para desativar)';

  @override
  String get allowedPeers => 'IDs dos pares permitidos, um por linha';

  @override
  String get rotateMembers => 'Alternar o primeiro membro';
}
