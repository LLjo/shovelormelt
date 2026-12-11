<script lang="ts">
	import { formatCm } from '#lib/format.ts';
	import type { Situation } from './v2.ts';

	let { s }: { s: Situation } = $props();
</script>

<!-- The few numbers left, folded away. -->
<details class="collapse-arrow collapse bg-base-100 shadow-sm">
	<summary class="collapse-title font-semibold">More</summary>
	<div class="collapse-content space-y-3 text-sm">
		<dl class="grid grid-cols-3 gap-2">
			<div class="rounded-box bg-base-200 p-2">
				<dt class="text-xs text-base-content/80">Snow now</dt>
				<dd class="text-lg font-bold">{formatCm(s.depth[0]!)}</dd>
			</div>
			<div class="rounded-box bg-base-200 p-2">
				<dt class="text-xs text-base-content/80">New snow, 24 h</dt>
				<dd class="text-lg font-bold">{formatCm(s.newSnowCm)}</dd>
			</div>
			<div class="rounded-box bg-base-200 p-2">
				<dt class="text-xs text-base-content/80">How sure</dt>
				<dd class="text-lg font-bold">{s.sure}</dd>
			</div>
		</dl>
		<p class="text-xs text-base-content/80">Times are local to Bollnäs.</p>
	</div>
</details>
