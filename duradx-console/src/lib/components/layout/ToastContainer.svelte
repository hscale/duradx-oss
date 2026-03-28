<script lang="ts">
	import Toast from '$holocene/Toast.svelte';
	import { toastStore } from '$stores/toast.svelte';
</script>

<div
	aria-live="assertive"
	class="pointer-events-none fixed inset-0 z-50 flex flex-col items-end gap-2 px-4 py-6 sm:p-6"
>
	<div class="flex w-full flex-col items-end gap-2">
		{#each toastStore.toasts as toast (toast.id)}
			<Toast
				type={toast.type}
				message={toast.message}
				dismissible={toast.dismissible}
				ondismiss={() => toastStore.dismiss(toast.id)}
			/>
		{/each}
	</div>
</div>