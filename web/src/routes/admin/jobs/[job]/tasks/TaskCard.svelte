<script lang="ts">
	// One MCP task: status, its open questions as forms generated from each question's JSON Schema, decline and
	// cancel, and the result once it ended. Text from the task or its questions is always rendered as text.
	import { api, app } from '$lib/app.svelte';
	import { jobPath } from '$lib/scope';
	import { ApiError } from '$lib/api/client';
	import { toast } from '$lib/ui/toaster.svelte';
	import {
		answerContent,
		answerProblem,
		isTaskTerminal,
		questionFields,
		taskStatusLabel,
		taskStatusWord,
		validateAnswer,
		when,
		type TaskQuestion,
		type TaskView,
	} from '$lib/api/tasks';
	import Callout from '$lib/ui/Callout.svelte';
	import Status from '$lib/ui/Status.svelte';
	import type { StringKey } from '$lib/i18n/messages';
	import { t } from '$lib/i18n/locale.svelte';

	let {
		task,
		canWrite = false,
		onchange,
		onrefresh,
	}: {
		task: TaskView;
		canWrite?: boolean;
		/** Called with the task after an answer or cancel, so the list keeps up. */
		onchange?: (t: TaskView) => void;
		/** Called when the list should be read again (the task changed elsewhere). */
		onrefresh?: () => void;
	} = $props();

	const terminal = $derived(isTaskTerminal(task.status));
	/** taskStatusLabel builds its text in $lib/api/tasks; map the raw status to its catalog key at render. */
	const STATUS_LABEL: Record<string, StringKey> = {
		working: 'jobs.tasks.status.working',
		input_required: 'jobs.tasks.status.input_required',
		completed: 'jobs.tasks.status.completed',
		cancelled: 'jobs.tasks.status.cancelled',
		failed: 'jobs.tasks.status.failed',
		lost: 'jobs.tasks.status.lost',
	};
	const statusText = (s: string) => {
		const key = STATUS_LABEL[s];
		return key ? t(key) : taskStatusLabel(s);
	};
	let drafts = $state<Record<string, Record<string, string>>>({});
	let errors = $state<Record<string, string>>({});
	let busy = $state('');
	let notice = $state('');
	let cancelError = $state('');

	const draft = (key: string) => (drafts[key] ??= {});
	const paragraphs = (m: string) => m.split(/\n\s*\n/).filter((p) => p.trim());

	async function send(q: TaskQuestion, action: 'accept' | 'decline') {
		if (!canWrite || busy) return;
		errors[q.key] = '';
		notice = '';
		let content: Record<string, string> | undefined;
		if (action === 'accept') {
			const bad = validateAnswer(q.requested_schema, draft(q.key));
			if (bad) {
				errors[q.key] = bad;
				return;
			}
			content = answerContent(draft(q.key));
		}
		busy = q.key;
		try {
			const r = await api().answerMcpTask(task.task_id, {
				key: q.key,
				action,
				...(content ? { content } : {}),
			});
			onchange?.(r.task);
			toast(r.already_answered ? t('jobs.tasks.toast_already_answered') : t('jobs.tasks.toast_answer_sent'));
		} catch (e) {
			if (e instanceof ApiError && e.code === 'answered_elsewhere') {
				notice = answerProblem(e.code, e.message);
				onrefresh?.();
			} else {
				errors[q.key] =
					e instanceof ApiError
						? answerProblem(e.code, e.message)
						: e instanceof Error
							? e.message
							: String(e);
				if (e instanceof ApiError && e.status === 409) onrefresh?.();
			}
		} finally {
			busy = '';
		}
	}

	async function cancel() {
		if (!canWrite || busy || task.cancel_requested) return;
		busy = 'cancel';
		cancelError = '';
		try {
			const r = await api().cancelMcpTask(task.task_id);
			onchange?.(r.task);
			toast(t('jobs.tasks.toast_cancel_requested'));
		} catch (e) {
			cancelError =
				e instanceof ApiError ? answerProblem(e.code, e.message) : e instanceof Error ? e.message : String(e);
			if (e instanceof ApiError && e.status === 409) onrefresh?.();
		} finally {
			busy = '';
		}
	}
</script>

<article class="task" aria-label={t('jobs.tasks.task_aria', { tool: task.tool })}>
	<header class="task-head">
		<strong class="mono">{task.tool}</strong>
		<Status word={taskStatusWord(task.status)} label={statusText(task.status)} />
		{#if task.cancel_requested && !terminal}<span class="muted">{t('jobs.tasks.cancel_requested')}</span>{/if}
		<span class="muted task-when">{t('jobs.tasks.created', { when: when(task.created_at) })}</span>
	</header>
	{#if task.status_message}<p class="task-msg" dir="auto">{task.status_message}</p>{/if}
	<p class="muted task-meta">
		<span class="mono">{task.task_id}</span>
		{#if task.created_by}· {t('jobs.tasks.by', { name: task.created_by })}{/if}
		{#if task.terminal_at}· {t('jobs.tasks.ended', { when: when(task.terminal_at) })}{/if}
		{#if task.case_id}· <a href={jobPath(app.job, `/cases/${encodeURIComponent(task.case_id)}`)}>
				{t('jobs.tasks.case', { id: task.case_id })}
			</a>{/if}
	</p>

	{#if notice}<Callout kind="info" title={t('jobs.tasks.already_answered')}>{notice}</Callout>{/if}

	{#each task.questions as q (q.key)}
		{const fields = $derived(questionFields(q.requested_schema))}
		<form
			class="task-q"
			aria-label={t('jobs.tasks.question_aria', { key: q.key })}
			onsubmit={(e) => {
				e.preventDefault();
				void send(q, 'accept');
			}}
		>
			<fieldset disabled={!canWrite || busy !== ''}>
				{#each paragraphs(q.message) as p, i (i)}<p class="task-para" dir="auto">{p}</p>{/each}
				{#each fields as f (f.name)}
					{#if f.kind === 'choice'}
						<div class="field" role="radiogroup" aria-label={f.name}>
							<span class="label">{f.name}{f.required ? ' *' : ''}</span>
							{#each f.options as o (o)}
								<label class="toggle">
									<input
										type="radio"
										name={`${task.task_id}-${q.key}-${f.name}`}
										value={o}
										checked={draft(q.key)[f.name] === o}
										onchange={() => (draft(q.key)[f.name] = o)}
									/>
									{o}
								</label>
							{/each}
						</div>
					{:else}
						<label class="field">
							<span class="label">{f.name}{f.required ? ' *' : ''}</span>
							<textarea
								class="input"
								rows="3"
								value={draft(q.key)[f.name] ?? ''}
								oninput={(e) => (draft(q.key)[f.name] = e.currentTarget.value)}></textarea>
						</label>
					{/if}
				{/each}
				{#if errors[q.key]}<span class="field-err" role="alert" dir="auto">{errors[q.key]}</span>{/if}
				<div class="actions">
					<button class="btn primary" type="submit">
						{busy === q.key ? t('jobs.tasks.sending') : t('jobs.tasks.submit')}
					</button>
					<button class="btn" type="button" onclick={() => send(q, 'decline')}>
						{t('jobs.tasks.decline')}
					</button>
				</div>
			</fieldset>
		</form>
	{/each}

	{#if terminal && task.result}
		<div class="task-result">
			<Status
				word={task.result.ok ? 'ok' : 'err'}
				label={t('jobs.tasks.outcome', { outcome: statusText(task.result.outcome) })}
			/>
			{#if task.result.error}<p class="field-err" dir="auto">{task.result.error}</p>{/if}
			{#if task.result.retryable}<span class="muted">{t('jobs.tasks.retryable')}</span>{/if}
			{#if task.result.result !== undefined && task.result.result !== null}
				<pre class="mono task-json">{typeof task.result.result === 'string'
						? task.result.result
						: JSON.stringify(task.result.result, null, 2)}</pre>
			{/if}
		</div>
	{/if}

	{#if !terminal}
		<div class="actions">
			<button
				class="btn"
				type="button"
				disabled={!canWrite || busy !== '' || task.cancel_requested}
				onclick={cancel}
			>
				{task.cancel_requested
					? t('jobs.tasks.cancel_requested_btn')
					: busy === 'cancel'
						? t('jobs.tasks.cancelling')
						: t('jobs.tasks.cancel_task')}
			</button>
		</div>
		{#if cancelError}<span class="field-err" role="alert" dir="auto">{cancelError}</span>{/if}
	{/if}
</article>

<style>
	.task {
		display: grid;
		gap: 8px;
		padding: 12px 16px;
		border-bottom: 1px solid var(--border, #ddd);
	}
	.task-head {
		display: flex;
		flex-wrap: wrap;
		gap: 12px;
		align-items: center;
	}
	.task-when {
		margin-left: auto;
	}
	.task-msg,
	.task-meta,
	.task-para {
		margin: 0;
	}
	.task-para {
		white-space: pre-wrap;
	}
	.task-q fieldset {
		display: grid;
		gap: 8px;
		border: 0;
		padding: 0;
		margin: 0;
	}
	.task-json {
		max-height: 240px;
		overflow: auto;
		white-space: pre-wrap;
	}
</style>
