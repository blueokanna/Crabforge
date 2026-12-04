const [origin, site, selector, replies, since, args] = arguments;
if (location.protocol === 'chrome-error:') return {error: 'connection'};
if (location.origin !== origin) {
    const loginHost = {
        deepseek: 'platform.deepseek.com',
        chatglm: 'login.chatglm.cn',
        chatgpt: 'auth.openai.com',
    }[site];
    return {error: location.protocol === 'https:' && location.hostname === loginHost
        ? 'sign-in' : 'origin'};
}

const visible = element => element.getClientRects().length > 0 &&
    getComputedStyle(element).visibility === 'visible';
const chatContent = {
    doubao: '[data-message-id], [data-message-role], [data-testid=send_message], [data-testid=receive_message]',
    qwen: '.chat-round, [data-chat$="-answer"], [data-chat$="-question"]',
    yuanbao: '.agent-chat__list__item--ai, .agent-chat__bubble--human',
}[site] ?? '.ds-message, .assistant-message-item, [data-message-author-role], [data-workflow-entry], [data-workflow-items-first], [data-workflow-final-text]';
const inputs = [...document.querySelectorAll(selector)].filter(element =>
    visible(element) && !element.disabled && !element.readOnly &&
    !element.closest('[inert], [aria-disabled=true]') && !element.closest(chatContent));
const input = inputs.length === 1 ? inputs[0] : null;
const page = {document: performance.timeOrigin, path: location.pathname + location.search + location.hash};
const onPage = expected => page.document === expected.document && page.path === expected.path;
const generating = () => [...document.querySelectorAll({
    chatgpt: '[data-testid=stop-button]',
    chatglm: '.send-button--stop',
    doubao: '[data-testid=chat_input] :is([data-testid=chat_input_local_break_button], button[aria-label="停止生成"], button[class*="break-btn-"])',
    qwen: '[data-chat-input-bottom-bar] button:is([aria-label="停止生成"], [aria-label="停止回答"], [aria-label="Stop generating"])',
    yuanbao: '[data-input-bottom-toolbar] :is([data-new-input-control=stop], [aria-label="停止生成"], [aria-label="停止回答"])',
}[site] ?? ':not(*)')].some(visible);

function pageState() {
    const status = performance.getEntriesByType('navigation')[0]?.responseStatus ?? 0;
    if (status >= 400 && status !== 403) return {status};

    if (site === 'deepseek' && since !== null) {
        for (const entry of performance.getEntriesByType('resource').slice().reverse()) {
            if (entry.startTime < since || ![401, 403, 429, 451].includes(entry.responseStatus)) continue;
            const url = new URL(entry.name);
            if (url.origin === origin && /^\/api\/v0\/chat\//.test(url.pathname)) {
                return {status: entry.responseStatus};
            }
        }
    }

    const notices = [...document.querySelectorAll('h1, h2, [role=alert], [role=alertdialog], [role=dialog], [aria-live=assertive]')]
        .filter(element => visible(element) && !element.closest(chatContent) && !element.querySelector(chatContent))
        .map(element => (element.innerText ?? '').trim().slice(0, 1024));
    notices.push(document.title);
    if (!input && !document.querySelector(chatContent)) {
        notices.push((document.body?.innerText ?? '').trim().slice(0, 2048));
    }
    if (notices.some(text => /(?:\b(?:your|this) account\b.{0,80}\b(?:suspended|banned|disabled|restricted|deactivated|blocked|locked)\b|(?:账号|帐号|账户|帳號|帳戶).{0,16}(?:封禁|封号|封號|封停|封锁|禁用|停用|冻结|凍結|限制))/i.test(text))) {
        return {error: 'restricted'};
    }
    if (notices.some(text => /(?:^too many requests\b|^rate limit(?:ed| reached| exceeded)\b|^you(?: have|'ve) reached (?:the |your )?(?:usage|message|request) limit\b|请求过于频繁|请求频率过高|请求次数已达上限|已达到(?:消息|使用|请求)上限)/i.test(text))) {
        return {status: 429};
    }
    if (notices.some(text => /(?:verify (?:that )?you(?: are|'re) (?:a )?human|security verification|checking your browser|人机验证|人機驗證|安全验证|安全驗證|验证您是人类)/i.test(text)) ||
        [...document.querySelectorAll('iframe[src*="challenges.cloudflare.com"], iframe[src*="/recaptcha/"], iframe[src*="hcaptcha.com"]')].some(frame => {
            const bounds = frame.getBoundingClientRect();
            return visible(frame) && bounds.width >= 150 && bounds.height >= 45 && !frame.matches('[title="reCAPTCHA"]:not([src*="/bframe"])');
        })) {
        return {error: 'verification'};
    }
    if (status >= 400) return {status};

    const signIn = site === 'perplexity' ? 'nav button' : 'a, button, [role=button]';
    if (/^\/(?:auth\/)?(sign[_-]?in|login)(?:\/|$)/i.test(location.pathname) ||
        (site === 'chatgpt' && [...document.querySelectorAll('[data-testid=login-button], a[href^="/auth/login"]')].some(visible)) ||
        [...document.querySelectorAll(signIn)].some(button => visible(button) && !button.closest(chatContent) &&
            [button.getAttribute('aria-label'), button.innerText ?? button.textContent].some(text =>
                /^(登录|立即登录|登录账号|登入|登入帳戶|sign in|log in)$/i.test(text?.trim() ?? '')))) {
        return {error: 'sign-in'};
    }
    return {};
}

const state = pageState();
if (state.error || state.status) return state;
