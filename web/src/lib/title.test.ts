import { describe, expect, it } from 'vitest';
import { pageTitle, SITE_TITLE } from './title';

describe('pageTitle', () => {
	it('returns the site title when no page is given', () => {
		expect(pageTitle()).toBe(SITE_TITLE);
	});

	it('prefixes the page name', () => {
		expect(pageTitle('About')).toBe(`About | ${SITE_TITLE}`);
	});
});
