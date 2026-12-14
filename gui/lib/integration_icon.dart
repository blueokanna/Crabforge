import 'package:flutter/material.dart';
import 'package:flutter_svg/flutter_svg.dart';

import 'appearance.dart';
import 'material_symbols.dart';

class IntegrationEmblem extends StatelessWidget {
  const IntegrationEmblem({
    super.key,
    required this.child,
    this.active = false,
  });
  final Widget child;
  final bool active;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return ExcludeSemantics(
      child: AnimatedContainer(
        width: 48,
        height: 48,
        alignment: Alignment.center,
        duration: MaterialMotion.duration(context),
        curve: MaterialMotion.spatial,
        decoration: BoxDecoration(
          color: active
              ? colors.secondaryContainer
              : colors.surfaceContainerHighest,
          borderRadius: active ? MaterialShape.large : MaterialShape.extraLarge,
          border: MediaQuery.highContrastOf(context)
              ? Border.all(color: colors.outline)
              : null,
        ),
        child: IconTheme.merge(
          data: IconThemeData(
            color: active
                ? colors.onSecondaryContainer
                : colors.onSurfaceVariant,
          ),
          child: child,
        ),
      ),
    );
  }
}

/// Artwork for known integrations, with Material symbols for custom entries.
class IntegrationIcon extends StatelessWidget {
  const IntegrationIcon.client(this.id, {super.key, this.size = 22})
    : _client = true,
      web = false,
      remote = false,
      offline = false,
      model = null;

  const IntegrationIcon.provider(
    this.id, {
    super.key,
    this.size = 22,
    this.web = false,
    this.remote = false,
    this.offline = false,
    this.model,
  }) : _client = false;

  factory IntegrationIcon.configuredProvider(
    Map<String, dynamic> provider, {
    String? model,
    double size = 22,
  }) => IntegrationIcon.provider(
    provider['web_site'] ??
        (provider['antigravity_subscription'] == true ||
                provider['subscription_plugin'] == 'antigravity-plugin'
            ? 'antigravity'
            : provider['codex_subscription'] == true
            ? 'chatgpt'
            : provider['subscription_plugin'] == 'copilot-subscription'
            ? 'copilot'
            : provider['id']),
    web: provider['web_site'] != null,
    remote: provider['remote_gateway'] == true,
    offline: provider['offline_gguf'] != null,
    model: model,
    size: size,
  );

  final String id;
  final double size;
  final bool _client;
  final bool web, remote, offline;
  final String? model;

  static const _clients = {
    'agy': 'antigravity-color.svg',
    'aionui': 'aionui.svg',
    'air': 'air.svg',
    'air-ide': 'air.svg',
    'alma': 'alma.png',
    'antigravity': 'antigravity-color.svg',
    'antigravity-cli': 'antigravity-color.svg',
    'aside': 'aside.svg',
    'astrbot': 'astrbot.svg',
    'atomcode': 'atomcode.png',
    'avibe': 'avibe.png',
    'cherrystudio': 'cherrystudio-color.svg',
    'cindy': 'cindy.png',
    'claude': 'claudecode-color.svg',
    'claude-code': 'claudecode-color.svg',
    'claude-desktop': 'claude-color.svg',
    'claude-science': 'claude-color.svg',
    'cline': 'cline.svg',
    'codebuddy': 'codebuddy-color.svg',
    'codex': 'codex-color.svg',
    'commandcode': 'commandcode.svg',
    'copilot': 'githubcopilot.svg',
    'copilot-jetbrains': 'githubcopilot.svg',
    'craft-agents': 'craft-agents-color.svg',
    'crush': 'crush.png',
    'cursor': 'cursor.svg',
    'cursor-local': 'cursor.svg',
    'deveco': 'deveco-color.svg',
    'devin': 'devin.svg',
    'dim': 'dim-color.svg',
    'droid': 'factory.svg',
    'ds-bot': 'deepseek-color.svg',
    'dsh': 'deepseek-color.svg',
    'deepseek-harness': 'deepseek-color.svg',
    'empryo': 'empryo-color.svg',
    'fx': 'fx.svg',
    'gemini': 'gemini-color.svg',
    'goose': 'goose.svg',
    'grok': 'grok.svg',
    'grok-app': 'grok.svg',
    'hanako': 'hanako.png',
    'hermes': 'hermes.svg',
    'jcode': 'jcode.svg',
    'kigi': 'kigi.svg',
    'kimi': 'kimi.svg',
    'kiro': 'kiro-color.svg',
    'kiro-crew': 'kiro-color.svg',
    'kirocrew': 'kiro-color.svg',
    'kun': 'kun.png',
    'liveagent': 'liveagent-color.svg',
    'lody': 'lody.png',
    'mimocode': 'mimocode.svg',
    'minimax-code': 'minimax-color.svg',
    'miniq': 'miniq-color.svg',
    'morph': 'mistermorph-color.svg',
    'mothx': 'mothx.png',
    'mu': 'mu.svg',
    'nanobot': 'nanobot-color.svg',
    'nowledge-mem': 'nowledge-mem.png',
    'obsidian': 'obsidian.svg',
    'ocr': 'open-code-review.svg',
    'omo': 'omo.svg',
    'omp': 'omp.svg',
    'openbot': 'openbot.png',
    'openchamber': 'openchamber.svg',
    'openclaw': 'openclaw.svg',
    'opencode': 'opencode.svg',
    'openmausbot': 'openmausbot-color.svg',
    'paimon': 'paimon.svg',
    'penguin': 'penguin-color.svg',
    'pi': 'pi.svg',
    'prime-agent': 'prime-agent.svg',
    'qoder': 'qoder.svg',
    'qoder-cn': 'qoder.svg',
    'qwen': 'qwen-color.svg',
    'qwenpaw': 'qwenpaw.svg',
    'raycast': 'raycast.svg',
    'reasonix': 'reasonix-color.svg',
    'shelley': 'shelley-color.svg',
    'snow': 'snow.png',
    'stepcode': 'stepfun-color.svg',
    't3code': 't3code.svg',
    'trae': 'trae-color.svg',
    'trae-cn': 'trae-color.svg',
    'tuanjie-cowork': 'tuanjie-cowork-color.svg',
    'vibe': 'mistral-color.svg',
    'vscode': 'vscode.svg',
    'vscode-insiders': 'vscode.svg',
    'vscodium': 'vscodium-color.svg',
    'workbuddy': 'workbuddy-color.svg',
    'workbuddy-ai': 'workbuddy-color.svg',
    'zcode': 'zcode.png',
    'zed': 'zed.svg',
    'zoo-code': 'zoo-code.png',
  };

  static const _providerFamilies = {
    '302ai': 'ai302-color.svg',
    'aigocode': 'aigocode.png',
    'aihubmix': 'aihubmix-color.svg',
    'alibaba': 'bailian-color.svg',
    'anthropic': 'claude-color.svg',
    'antigravity': 'antigravity-color.svg',
    'azure': 'azure-color.svg',
    'baidu': 'baiducloud-color.svg',
    'bailian': 'bailian-color.svg',
    'bedrock': 'bedrock-color.svg',
    'chatglm': 'chatglm.png',
    'chatgpt': 'openai.svg',
    'cherryin': 'cherryin-color.svg',
    'clinepass': 'cline.svg',
    'commandcode': 'commandcode.svg',
    'copilot': 'githubcopilot.svg',
    'deepseek': 'deepseek-color.svg',
    'fireworks': 'fireworks-color.svg',
    'gmicloud': 'gmicloud.svg',
    'google': 'gemini-color.svg',
    'gpustack': 'gpustack.png',
    'groq': 'groq.svg',
    'huaweicloud': 'huaweicloud-color.svg',
    'kilo': 'kilo.svg',
    'kimi': 'kimi.svg',
    'lmstudio': 'lmstudio.svg',
    'longcat': 'longcat.svg',
    'minimax': 'minimax-color.svg',
    'mistral': 'mistral-color.svg',
    'mlx': 'mlx-serve.png',
    'modelscope': 'modelscope-color.svg',
    'moonshot': 'kimi.svg',
    'nous': 'nousresearch.svg',
    'nvidia': 'nvidia-color.svg',
    'ollama': 'ollama.svg',
    'omlx': 'omlx.svg',
    'openai': 'openai.svg',
    'opencode': 'opencode.svg',
    'openrouter': 'openrouter.svg',
    'perplexity': 'perplexity-color.svg',
    'pipellm': 'pipellm-color.svg',
    'qwen': 'qwen-color.svg',
    'qwencloud': 'qwen-color.svg',
    'siliconflow': 'siliconcloud-color.svg',
    'stepfun': 'stepfun-color.svg',
    'tencent': 'tencentcloud-color.svg',
    'together': 'together-color.svg',
    'vercel': 'vercel.svg',
    'volcengine': 'volcengine-color.svg',
    'byteplus-modelark': 'volcengine-color.svg',
    'voyage': 'voyage-color.svg',
    'workbuddy': 'workbuddy-color.svg',
    'zcode': 'zcode.png',
    'qoder': 'qoder.svg',
    'kiro': 'kiro-color.svg',
    'trae': 'trae-color.svg',
    'xai': 'xai.svg',
    'xiaomi': 'xiaomimimo.svg',
    'yylx': 'yylx.svg',
    'zai': 'zai.svg',
    'zhipu': 'zhipu-color.svg',
  };

  static const _coloredSvg = {
    'astrbot.svg',
    'open-code-review.svg',
    'qwenpaw.svg',
  };

  static const _webArtwork = {
    'doubao': 'doubao-web.png',
    'qwen': 'qwen-web.png',
    'yuanbao': 'yuanbao-web.png',
  };

  static final _modelFamily = RegExp(
    r'^(?:global\.|us\.|eu\.|apac\.|jp\.|au\.)?'
    r'(o[134](?=$|[-_.:\s])|[a-z]+)(?=$|[0-9_.:\s-])',
  );

  static String? _modelArtwork(String model) {
    final name = model.trim().toLowerCase().split('/').last;
    return switch (_modelFamily.firstMatch(name)?.group(1)) {
      'anthropic' || 'claude' => 'claude-color.svg',
      'chatglm' => 'chatglm.png',
      'deepseek' => 'deepseek-color.svg',
      'doubao' => 'doubao-color.svg',
      'gemini' => 'gemini-color.svg',
      'gemma' => 'gemma-color.svg',
      'glm' || 'zhipu' => 'zhipu-color.svg',
      'gpt' || 'openai' || 'o1' || 'o3' || 'o4' => 'openai.svg',
      'grok' || 'xai' => 'grok.svg',
      'hunyuan' => 'hunyuan-color.svg',
      'kimi' || 'moonshot' || 'moonshotai' => 'kimi.svg',
      'llama' || 'meta' => 'meta-color.svg',
      'longcat' => 'longcat.svg',
      'mimo' => 'xiaomimimo.svg',
      'minimax' => 'minimax-color.svg',
      'nemotron' || 'nvidia' => 'nvidia-color.svg',
      'mistral' ||
      'mixtral' ||
      'codestral' ||
      'devstral' => 'mistral-color.svg',
      'perplexity' || 'sonar' => 'perplexity-color.svg',
      'qwen' || 'qwq' || 'qvq' => 'qwen-color.svg',
      'step' || 'stepfun' => 'stepfun-color.svg',
      'zai' => 'zai.svg',
      _ => null,
    };
  }

  String? get _artwork {
    if (_client) return _clients[id.trim().toLowerCase().replaceAll(' ', '-')];
    if (model case final name?) {
      final artwork = _modelArtwork(name);
      if (artwork != null || !web) return artwork;
    }
    if (remote || offline) return null;
    final provider = id.toLowerCase();
    if (provider == 'google-vertex') return 'vertexai-color.svg';
    final family = provider.split('-').first;
    return (web ? _webArtwork[family] : null) ?? _providerFamilies[family];
  }

  Widget _fallback() {
    if (_client) {
      return Icon(switch (id) {
        'ante' => CrabforgeSymbols.groupWork,
        'muse' || 'pencil' || 'openpencil' => CrabforgeSymbols.editSquare,
        'newmax' => CrabforgeSymbols.bolt,
        'paseo' => CrabforgeSymbols.altRoute,
        _ => CrabforgeSymbols.terminal,
      }, size: size);
    }
    return Icon(switch (id) {
      _ when web => CrabforgeSymbols.language,
      _ when offline || model != null => CrabforgeSymbols.memory,
      _ when remote || id == 'remote-gateway' =>
        CrabforgeSymbols.settingsEthernet,
      _ => CrabforgeSymbols.dns,
    }, size: size);
  }

  @override
  Widget build(BuildContext context) {
    final file = _artwork;
    if (file == null) return _fallback();
    final path = 'brands/$file';
    if (file.endsWith('.png')) {
      return Image.asset(
        path,
        package: 'crabforge_assets',
        width: size,
        height: size,
        cacheWidth: (size * MediaQuery.devicePixelRatioOf(context)).ceil(),
        excludeFromSemantics: true,
        errorBuilder: (_, _, _) => _fallback(),
      );
    }
    final colored = file.endsWith('-color.svg') || _coloredSvg.contains(file);
    return SvgPicture.asset(
      path,
      package: 'crabforge_assets',
      width: size,
      height: size,
      colorFilter: colored
          ? null
          : ColorFilter.mode(
              IconTheme.of(context).color ??
                  Theme.of(context).colorScheme.onSurface,
              BlendMode.srcIn,
            ),
      excludeFromSemantics: true,
      errorBuilder: (_, _, _) => _fallback(),
    );
  }
}
