export const SITE_TITLE = 'Shovel or Melt';

/** Page title, optionally prefixed with a page name. */
export function pageTitle(page?: string): string {
	return page ? `${page} | ${SITE_TITLE}` : SITE_TITLE;
}
