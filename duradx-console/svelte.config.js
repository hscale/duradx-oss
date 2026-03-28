import adapter from '@sveltejs/adapter-static';

/** @type {import('@sveltejs/kit').Config} */
const config = {
	kit: {
		adapter: adapter({
			pages: 'build',
			assets: 'build',
			fallback: 'index.html',
			precompress: false,
			strict: true
		}),
		alias: {
			$components: 'src/lib/components',
			$stores: 'src/lib/stores',
			$services: 'src/lib/services',
			$api: 'src/lib/api',
			$types: 'src/lib/types',
			$utils: 'src/lib/utils',
			$holocene: 'src/lib/holocene',
			$utilities: 'src/lib/utilities',
			$builder: 'src/lib/builder'
		}
	}
};

export default config;