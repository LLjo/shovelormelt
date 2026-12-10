import { defineEnvVars } from '@sveltejs/kit/env';

export const variables = defineEnvVars({
	PUBLIC_API_BASE: {
		public: true,
		static: true,
		description: 'Base URL of the Shovel or Melt API, without a trailing slash.',
		schema: (value) => (value || 'https://api.shovelormelt.com').replace(/\/+$/, '')
	}
});
