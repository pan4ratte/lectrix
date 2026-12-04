<script lang="ts">
	// A date field's calendar (section 6.15): a field whose format script takes a date (and
	// no time) gets a button at its right edge, shown while the field is pointed at or used;
	// Alt+Down in the field opens it too. The day picked is written in the field's format,
	// and filled in as if typed.
	import { CalendarDate, today, getLocalTimeZone, type DateValue } from '@internationalized/date';
	import { CalendarDays, ChevronLeft, ChevronRight } from '@lucide/svelte';
	import { Calendar, Popover } from 'bits-ui';

	import type { CalendarDay } from './fields.ts';

	interface Props {
		/** The field's accessible name. */
		label: string;
		/** The date the field holds, if any: the calendar opens at it. */
		value: CalendarDay | null;
		open: boolean;
		onpick: (day: CalendarDay) => void;
	}

	let { label, value, open = $bindable(), onpick }: Props = $props();

	const picked = $derived(value ? new CalendarDate(value.year, value.month, value.day) : undefined);
</script>

<Popover.Root bind:open>
	<Popover.Trigger class="form-date" tabindex={-1} aria-label="Pick a date for {label}" data-tip={open ? undefined : 'Pick a date (Alt+Down)'}>
		<CalendarDays size={14} />
	</Popover.Trigger>
	<Popover.Portal>
		<Popover.Content class="adjust-panel date-panel" side="bottom" align="end" sideOffset={4}>
			<Calendar.Root
				type="single"
				value={picked}
				placeholder={picked ?? today(getLocalTimeZone())}
				weekdayFormat="short"
				fixedWeeks
				onValueChange={(day: DateValue | undefined) => {
					if (!day) return;
					open = false;
					onpick({ year: day.year, month: day.month, day: day.day });
				}}
			>
				{#snippet children({ months, weekdays })}
					<Calendar.Header class="date-header">
						<Calendar.PrevButton class="icon-button" aria-label="Previous month"><ChevronLeft size={16} /></Calendar.PrevButton>
						<Calendar.Heading class="text-sm font-semibold" />
						<Calendar.NextButton class="icon-button" aria-label="Next month"><ChevronRight size={16} /></Calendar.NextButton>
					</Calendar.Header>
					{#each months as month (month.value.toString())}
						<Calendar.Grid class="date-grid">
							<Calendar.GridHead>
								<Calendar.GridRow class="date-row">
									{#each weekdays as day, i (i)}
										<Calendar.HeadCell class="date-weekday">{day.slice(0, 2)}</Calendar.HeadCell>
									{/each}
								</Calendar.GridRow>
							</Calendar.GridHead>
							<Calendar.GridBody>
								{#each month.weeks as week, w (w)}
									<Calendar.GridRow class="date-row">
										{#each week as date (date.toString())}
											<Calendar.Cell {date} month={month.value} class="p-0">
												<Calendar.Day class="date-day" />
											</Calendar.Cell>
										{/each}
									</Calendar.GridRow>
								{/each}
							</Calendar.GridBody>
						</Calendar.Grid>
					{/each}
				{/snippet}
			</Calendar.Root>
		</Popover.Content>
	</Popover.Portal>
</Popover.Root>
