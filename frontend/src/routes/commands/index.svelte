<script lang="ts">
    import { onMount } from "svelte"
    import { invoke } from "@tauri-apps/api/core"
    import { Space } from "@svelteuidev/core"
    import HDivider from "@/components/elements/HDivider.svelte"
    import Footer from "@/components/Footer.svelte"

    interface Command {
        pack: string; index: number | null; id: string; kind: string
        value: string; phrases: Record<string, string[]>; script: string
    }

    const kinds: Record<string, string> = { url: "Открыть сайт", open: "Открыть программу или файл", cli: "Команда консоли", lua: "Lua-скрипт" }
    const hints: Record<string, string> = { url: "https://youtube.com", open: "C:\\Program Files\\App\\app.exe", cli: "shutdown /s /t 60" }
    const langs: Record<string, string> = { "*": "любой язык", ru: "русский", en: "английский", ua: "украинский" }

    let commands: Command[] = []
    let search = ""
    let edit: Command | null = null
    let texts: Record<string, string> = {}
    let message = ""
    let confirmDelete = false

    $: shown = commands.filter(c =>
        (c.id + " " + Object.values(c.phrases).flat().join(" ")).toLowerCase().includes(search.toLowerCase()))

    async function load() {
        try { commands = await invoke<Command[]>("list_editable_commands") }
        catch (e) { message = String(e) }
    }
    onMount(load)

    function open(c?: Command) {
        edit = c ? { ...c } : { pack: "", index: null, id: "", kind: "url", value: "", phrases: { "*": [] }, script: 'jarvis.audio.play_ok()\nreturn { chain = true }\n' }
        texts = Object.fromEntries(Object.entries(edit.phrases).map(([lang, list]) => [lang, list.join("\n")]))
        if (!Object.keys(texts).length) texts = { "*": "" }
        message = ""
        confirmDelete = false
    }

    async function run(action: string, args: Record<string, unknown>, done: string) {
        try {
            await invoke(action, args)
            edit = null
            await load()
            message = done + ". Перезапустите Jarvis, чтобы изменения заработали."
        } catch (e) { message = String(e) }
    }

    function save() {
        const phrases = Object.fromEntries(Object.entries(texts).map(([lang, text]) => [lang, text.split("\n")]))
        run("save_command", { data: { ...edit, phrases } }, "Команда сохранена")
    }

    function remove() {
        if (!confirmDelete) { confirmDelete = true; return }
        run("delete_command", { pack: edit?.pack, index: edit?.index }, "Команда удалена")
    }
</script>

<Space h="xl" />

{#if message}<p class="message" role="status">{message}</p>{/if}

{#if edit}
    <label>Имя (латиницей)<input bind:value={edit.id} placeholder="youtube" /></label>

    {#if kinds[edit.kind]}
        <label>Что делает
            <select bind:value={edit.kind}>
                {#each Object.entries(kinds) as [key, name]}<option value={key}>{name}</option>{/each}
            </select>
        </label>
        {#if edit.kind === "lua"}
            <label>Код скрипта<textarea rows="8" class="code" spellcheck="false" bind:value={edit.script}></textarea></label>
        {:else}
            <label>Значение<input bind:value={edit.value} placeholder={hints[edit.kind]} /></label>
        {/if}
    {:else}
        <p class="note">Тип «{edit.kind}»: здесь можно изменить имя и фразы, действие останется прежним.</p>
    {/if}

    {#each Object.keys(texts) as lang}
        <label>Фразы, {langs[lang] ?? lang} (по одной в строке)<textarea rows="5" bind:value={texts[lang]}></textarea></label>
    {/each}

    <div class="actions">
        <button class="primary" on:click={save}>Сохранить</button>
        <button on:click={() => { edit = null; message = "" }}>Отмена</button>
        {#if edit.index !== null}
            <button class="danger" on:click={remove}>{confirmDelete ? "Точно удалить?" : "Удалить"}</button>
        {/if}
    </div>
{:else}
    <div class="actions">
        <input type="search" bind:value={search} placeholder="Поиск по имени или фразе" aria-label="Поиск" />
        <button class="primary" on:click={() => open()}>Добавить</button>
    </div>

    <ul>
        {#each shown as c}
            <li>
                <button class="row" on:click={() => open(c)}>
                    <strong>{Object.values(c.phrases).flat()[0] ?? "без фраз"}</strong>
                    <small>{c.id}, {kinds[c.kind]?.toLowerCase() ?? c.kind}</small>
                </button>
            </li>
        {:else}
            <li class="note">{search ? "Ничего не найдено." : "Команд пока нет. Нажмите «Добавить»."}</li>
        {/each}
    </ul>
{/if}

<HDivider />
<Footer />

<style>
    label { display: block; margin-bottom: 14px; color: #c1c2c5; font-size: 14px; }
    input, select, textarea {
        box-sizing: border-box; width: 100%; margin-top: 4px; padding: 9px 11px;
        background: #1a1b1e; color: #fff; border: 1px solid #373a40; border-radius: 6px; font: inherit;
    }
    textarea { resize: vertical; }
    .code { font-family: monospace; font-size: 13px; }
    button {
        padding: 9px 14px; background: transparent; color: #fff; cursor: pointer;
        border: 1px solid #373a40; border-radius: 6px; font: inherit;
    }
    button:hover { border-color: #909296; }
    :is(input, select, textarea, button):focus-visible { outline: 2px solid #228be6; outline-offset: 1px; }
    .primary { background: #1971c2; border-color: #1971c2; }
    .danger { margin-left: auto; color: #ff8787; }
    .actions { display: flex; gap: 8px; align-items: center; }
    .actions input { margin: 0; }
    ul { list-style: none; padding: 0; }
    .row { display: block; width: 100%; margin-bottom: 6px; text-align: left; background: #1a1b1e; }
    strong, small { display: block; overflow-wrap: anywhere; }
    small, .note { color: #909296; }
    .message { padding: 10px 12px; background: #25262b; border-radius: 6px; color: #fff; }
</style>
