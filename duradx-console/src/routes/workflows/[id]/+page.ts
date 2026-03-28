import { error } from '@sveltejs/kit';
import type { PageLoad } from './$types';

export const load: PageLoad = ({ params }) => {
	const { id } = params;
	if (!id || id.trim() === '') {
		error(404, 'Workflow ID is required');
	}
	return { id };
};
