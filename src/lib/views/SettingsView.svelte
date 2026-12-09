<script lang="ts">
  import { message, store } from "../store.svelte";
  import { languages, text } from "../strings.svelte";
  import type { Settings, Theme } from "../types";

  const t = $derived(text.settings);
  /** Fixed colors for each theme's preview, so every card shows its own theme whatever is on. */
  interface Preview {
    frame: string;
    surface: string;
    accent: string;
    line: string;
  }
  const light: Preview = { frame: "#e4e4e7", surface: "#ffffff", accent: "#4f46e5", line: "#c7d2fe" };
  const dark: Preview = { frame: "#09090b", surface: "#27272a", accent: "#6366f1", line: "#3f3f46" };
  const themes: { id: Theme; preview: Preview; split?: Preview }[] = [
    { id: "system", preview: light, split: dark },
    { id: "light", preview: light },
    { id: "dark", preview: dark },
    { id: "midnight", preview: { frame: "#100e1c", surface: "#25223a", accent: "#8f84ea", line: "#3d3858" } },
    { id: "graphite", preview: { frame: "#0a0a0a", surface: "#262626", accent: "#a3a3a3", line: "#404040" } },
    { id: "lavender", preview: { frame: "#ebe6f3", surface: "#ffffff", accent: "#8b3fd9", line: "#e2d3f7" } },
  ];

  let error = $state<string | null>(null);
  let restarting = $state(false);
  let declined = $state(false);

  async function update(patch: Partial<Settings>): Promise<void> {
    error = null;
    try {
      await store.updateSettings(patch);
    } catch (e) {
      error = message(e);
    }
  }

  async function restart(): Promise<void> {
    restarting = true;
    declined = false;
    try {
      declined = !(await store.restartAsAdmin());
    } catch (e) {
      error = message(e);
    } finally {
      restarting = false;
    }
  }
</script>

<h2 class="text-xl font-semibold">{t.title}</h2>

{#if error}
  <p class="mt-4 rounded-md bg-red-50 p-3 text-sm text-red-700 dark:bg-red-950/40 dark:text-red-300">{error}</p>
{/if}

<div class="mt-6 flex max-w-2xl flex-col divide-y divide-zinc-200 rounded-lg border border-zinc-200 dark:divide-zinc-800 dark:border-zinc-800">
  {#if store.admin.canElevate}
    <div class="px-4 py-4">
      <label class="flex items-start gap-3">
        <input
          type="checkbox"
          checked={store.settings.alwaysAdmin}
          onchange={(event) => update({ alwaysAdmin: event.currentTarget.checked })}
          class="mt-1 accent-indigo-500"
        />
        <span>
          <span class="block text-sm font-medium">{t.alwaysAdmin}</span>
          <span class="block text-xs text-zinc-500">{t.alwaysAdminHint}</span>
          <span class="block text-xs text-zinc-400">{t.alwaysAdminDev}</span>
        </span>
      </label>
      <div class="mt-3 ml-7 flex flex-wrap items-center gap-3 text-xs">
        <span class={store.admin.elevated ? "text-emerald-600 dark:text-emerald-400" : "text-zinc-500"}>
          {store.admin.elevated ? t.elevated : t.notElevated}
        </span>
        {#if !store.admin.elevated}
          <button
            type="button"
            disabled={restarting || store.busy}
            onclick={restart}
            class="rounded-md border border-zinc-300 px-2.5 py-1 hover:bg-zinc-100 disabled:opacity-50 dark:border-zinc-700 dark:hover:bg-zinc-800"
          >
            {t.restartNow}
          </button>
        {/if}
      </div>
      {#if store.admin.declined || declined}
        <p class="mt-2 ml-7 text-xs text-amber-600 dark:text-amber-400">{t.declined}</p>
      {/if}
    </div>
  {/if}

  <label class="flex items-start gap-3 px-4 py-4">
    <input
      type="checkbox"
      checked={store.settings.dryRunByDefault}
      onchange={(event) => update({ dryRunByDefault: event.currentTarget.checked })}
      class="mt-1 accent-indigo-500"
    />
    <span>
      <span class="block text-sm font-medium">{t.dryRun}</span>
      <span class="block text-xs text-zinc-500">{t.dryRunHint}</span>
    </span>
  </label>

  <label class="flex items-start gap-3 px-4 py-4">
    <input
      type="checkbox"
      checked={store.settings.hideUnavailable}
      onchange={(event) => update({ hideUnavailable: event.currentTarget.checked })}
      class="mt-1 accent-indigo-500"
    />
    <span>
      <span class="block text-sm font-medium">{t.hideUnavailable}</span>
      <span class="block text-xs text-zinc-500">{t.hideUnavailableHint}</span>
    </span>
  </label>

  {#if store.isWindows}
    <label class="flex items-start gap-3 px-4 py-4">
      <input
        type="checkbox"
        checked={store.settings.noDesktopShortcuts}
        onchange={(event) => update({ noDesktopShortcuts: event.currentTarget.checked })}
        class="mt-1 accent-indigo-500"
      />
      <span>
        <span class="block text-sm font-medium">{t.noDesktopShortcuts}</span>
        <span class="block text-xs text-zinc-500">{t.noDesktopShortcutsHint}</span>
      </span>
    </label>
  {/if}

  <label class="flex items-center gap-4 px-4 py-4">
    <span>
      <span class="block text-sm font-medium">{t.language}</span>
      <span class="block text-xs text-zinc-500">{t.languageHint}</span>
    </span>
    <select
      value={store.settings.language}
      onchange={(event) => update({ language: event.currentTarget.value as Settings["language"] })}
      class="ml-auto rounded-md border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-900"
    >
      <option value="system">{t.languageSystem}</option>
      {#each languages as language (language.value)}
        <option value={language.value}>{language.label}</option>
      {/each}
    </select>
  </label>

  <div class="px-4 py-4">
    <span class="text-sm font-medium">{t.theme}</span>
    <div class="mt-3 grid grid-cols-2 gap-3 sm:grid-cols-3" role="radiogroup" aria-label={t.theme}>
      {#each themes as theme (theme.id)}
        {@const selected = store.settings.theme === theme.id}
        <button
          type="button"
          role="radio"
          aria-checked={selected}
          onclick={() => update({ theme: theme.id })}
          class="rounded-lg border p-2 text-left transition-colors {selected
            ? 'border-indigo-500 ring-1 ring-indigo-500'
            : 'border-zinc-200 hover:border-zinc-400 dark:border-zinc-800 dark:hover:border-zinc-600'}"
        >
          <span class="flex h-16 overflow-hidden rounded-md">
            {#each theme.split ? [theme.preview, theme.split] : [theme.preview] as p, i (i)}
              <span class="flex flex-1 flex-col gap-1.5 p-2" style:background={p.frame}>
                <span class="h-1.5 w-6 rounded-full" style:background={p.accent}></span>
                <span class="flex flex-1 items-center gap-1.5 rounded px-1.5" style:background={p.surface}>
                  <span class="size-2 shrink-0 rounded-full" style:background={p.accent}></span>
                  <span class="h-1 flex-1 rounded-full" style:background={p.line}></span>
                </span>
              </span>
            {/each}
          </span>
          <span class="mt-2 block text-sm font-medium">{t.themes[theme.id]}</span>
          <span class="block text-xs text-zinc-500">{t.themeHints[theme.id]}</span>
        </button>
      {/each}
    </div>
  </div>

  {#if store.platform?.os === "linux"}
    <label class="flex items-start gap-3 px-4 py-4">
      <input
        type="checkbox"
        checked={store.settings.linuxPreferNative}
        onchange={(event) => update({ linuxPreferNative: event.currentTarget.checked })}
        class="mt-1 accent-indigo-500"
      />
      <span>
        <span class="block text-sm font-medium">{t.preferNative}</span>
        <span class="block text-xs text-zinc-500">{t.preferNativeHint}</span>
      </span>
    </label>
  {/if}

  <div class="flex flex-wrap items-center gap-4 px-4 py-4">
    <span>
      <span class="block text-sm font-medium">{text.update.title}</span>
      <span class="block text-xs text-zinc-500">
        {store.platform ? text.update.version(store.platform.version) : ""}
        {#if store.upToDate}· {text.update.upToDate}{/if}
      </span>
      {#if store.updateError}
        <span class="block text-xs text-red-600 dark:text-red-400">{store.updateError}</span>
      {/if}
    </span>
    <button
      type="button"
      disabled={store.checkingUpdate}
      onclick={() => store.checkForUpdate()}
      class="ml-auto rounded-md border border-zinc-300 px-3 py-1.5 text-sm hover:bg-zinc-100 disabled:opacity-50 dark:border-zinc-700 dark:hover:bg-zinc-800"
    >
      {store.checkingUpdate ? text.update.checking : text.update.check}
    </button>
  </div>

  {#if store.isWindows}
    <div class="flex items-center gap-4 px-4 py-4">
      <span>
        <span class="block text-sm font-medium">{t.wslDistro}</span>
        <span class="block text-xs text-zinc-500">{t.wslDistroHint}</span>
      </span>
      <span class="ml-auto text-sm text-zinc-600 dark:text-zinc-300">
        {store.settings.wslDistro ?? t.wslDistroDefault}
      </span>
    </div>
  {/if}
</div>
