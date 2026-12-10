// Not linted or type-checked (eslint.config.js, `npm run check`): it imports the build output in .deploy/, which only exists after `npm run stage-deploy`.
// Front door for the SvelteKit Worker: sends plain-HTTP requests to https, then hands over to the
// adapter's Worker. Static assets would otherwise be served over http without the Worker seeing them.
import app from './.deploy/bundle/index.js';

export default {
	fetch(request, env, ctx) {
		const url = new URL(request.url);
		// CF-Visitor is Cloudflare's own record of the client's scheme; `wrangler dev` reports the route's http host.
		const visitor = request.headers.get('cf-visitor') ?? '';
		if (visitor.includes('"scheme":"http"') && url.hostname === 'shovelormelt.com') {
			url.protocol = 'https:';
			url.port = '';
			return Response.redirect(url.toString(), 301);
		}
		return app.fetch(request, env, ctx);
	}
};
