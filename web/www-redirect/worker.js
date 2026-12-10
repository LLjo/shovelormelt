export default {
	fetch(request) {
		const url = new URL(request.url);
		url.protocol = 'https:';
		url.hostname = 'shovelormelt.com';
		url.port = '';
		return Response.redirect(url.toString(), 308);
	}
};
