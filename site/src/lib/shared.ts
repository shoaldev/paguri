export const appName = 'Paguri';
export const docsRoute = '/docs';
export const repoUrl = 'https://github.com/shoaldev/paguri';
export const siteUrl = 'https://shoaldev.github.io/paguri';

// Only pre-releases exist until 0.1.0. When it is out, this is
// `curl -fsSL ${siteUrl}/install.sh | sh`.
export const installCommand = `curl -fsSL ${siteUrl}/install.sh | PAGURI_CHANNEL=preview sh`;
