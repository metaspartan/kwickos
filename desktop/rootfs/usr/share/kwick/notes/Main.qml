import QtQuick
import QtCore
import QtQuick.Window
import QtQuick.Layouts
import QtQuick.Controls.Basic
import QtQuick.Dialogs
import "file:///usr/share/kwick/qml/touch"

ApplicationWindow {
    id: win
    visible: false
    width: 1120
    height: 740
    minimumWidth: 320
    minimumHeight: 420
    title: "Notes"
    color: Look.window
    font.family: Look.sans

    property var notes: []
    property var folders: []
    property string dir: ""
    property string attachDir: ""
    property string folder: "*"
    property string lastFolder: ""
    property string selected: ""
    property string query: ""
    property var results: null
    property string sort: "modified"
    property bool grouped: true
    property bool sidebarWanted: true
    property string stamp: ""
    property bool ready: false
    property bool saving: false
    property bool saveAgain: false
    property var fresh: ({})
    property var pendingPage: []
    property int searchSeq: 0
    property var toastAction: null
    property real lastPurge: 0

    readonly property bool wide: width >= 980
    readonly property bool compact: width < 680
    readonly property bool sidebarDocked: width >= 800
    readonly property bool sidebarShown: sidebarWanted && sidebarDocked
    readonly property bool efficient: typeof Platform !== "undefined" && Platform.efficient === true
    property bool sidebarDrawer: false
    property bool editingMobile: false
    property bool reloading: false
    readonly property bool drawerOpen: sidebarDrawer && !sidebarDocked
    onSidebarDockedChanged: sidebarDrawer = false
    onCompactChanged: if (!compact) editingMobile = false

    readonly property int availW: Screen.desktopAvailableWidth
    readonly property int availH: Screen.desktopAvailableHeight
    readonly property bool mobileFrame: Touch.tablet
    readonly property string screenKey: availW + "x" + availH
    property bool sized: false
    flags: mobileFrame ? (Qt.Window | Qt.FramelessWindowHint) : Qt.Window
    onMobileFrameChanged: {
        if (!visible)
            return
        if (mobileFrame)
            showMaximized()
        else
            showNormal()
    }

    Settings {
        id: winMem
        location: StandardPaths.writableLocation(StandardPaths.GenericConfigLocation) + "/kwick/notes.conf"
        category: "window"
    }

    function fitWindow() {
        var aw = availW, ah = availH
        if (aw <= 0 || ah <= 0) return false
        var w = Number(winMem.value(screenKey + "/width", 0))
        var h = Number(winMem.value(screenKey + "/height", 0))
        var m = String(winMem.value(screenKey + "/maximized", "false")) === "true"
        if (w >= minimumWidth && h >= minimumHeight && w <= aw && h <= ah) {
            width = w
            height = h
            return m
        }
        var dw = width, dh = height
        width = Math.max(minimumWidth, Math.min(dw, aw - 40))
        height = Math.max(minimumHeight, Math.min(dh, ah - 40))
        return m || dw > aw * 0.9 || dh > ah * 0.9
    }

    function rememberSize() {
        if (visibility === Window.Maximized || visibility === Window.FullScreen) {
            winMem.setValue(screenKey + "/maximized", true)
            return
        }
        if (visibility !== Window.Windowed) return
        winMem.setValue(screenKey + "/maximized", false)
        winMem.setValue(screenKey + "/width", width)
        winMem.setValue(screenKey + "/height", height)
    }

    Timer { id: memTimer; interval: 400; onTriggered: win.rememberSize() }
    onWidthChanged: if (sized) memTimer.restart()
    onHeightChanged: if (sized) memTimer.restart()
    onVisibilityChanged: if (sized) memTimer.restart()

    function toggleSidebar() {
        if (sidebarDocked)
            sidebarWanted = !sidebarWanted
        else
            sidebarDrawer = !sidebarDrawer
    }

    function hideSidebar() {
        if (sidebarDocked)
            sidebarWanted = false
        else
            sidebarDrawer = false
    }
    readonly property string prettyDir: dir.replace(StandardPaths.writableLocation(StandardPaths.HomeLocation).toString().replace("file://", ""), "~")
    readonly property var current: noteById(selected)
    readonly property bool inTrash: !!current && current.folder === ".trash"

    readonly property var counts: {
        const c = { "*": 0, ".trash": 0 }
        for (const n of notes) {
            c[n.folder] = (c[n.folder] || 0) + 1
            if (n.folder !== ".trash")
                c["*"]++
        }
        return c
    }
    readonly property int folderCount: folders.length
    readonly property var sideItems: {
        const out = [{ id: "*", name: "All Notes", glyph: "allnotes", depth: 0, count: counts["*"] || 0 },
                     { id: "", name: "Notes", glyph: "folder", depth: 0, count: counts[""] || 0 }]
        for (const f of folders)
            out.push({ id: f.id, name: f.name, glyph: "folder", depth: f.depth, count: counts[f.id] || 0 })
        if ((counts[".trash"] || 0) > 0 || folder === ".trash")
            out.push({ id: ".trash", name: "Recently Deleted", glyph: "trash", depth: 0, count: counts[".trash"] || 0, gap: true })
        return out
    }
    readonly property string folderTitle: query !== "" ? "Search" : folderName(folder)
    readonly property string countText: {
        let n = 0
        for (const r of rows)
            if (r.kind === "note")
                n++
        return query !== "" ? (n === 1 ? "1 result" : n + " results") : (n === 1 ? "1 note" : n + " notes")
    }
    readonly property var rows: build(notes, folder, query, results, sort, grouped)

    function noteById(id) {
        if (!id)
            return null
        for (const n of notes)
            if (n.id === id)
                return n
        return null
    }

    function folderName(f) {
        if (f === "*")
            return "All Notes"
        if (f === "")
            return "Notes"
        if (f === ".trash")
            return "Recently Deleted"
        const parts = String(f).split("/")
        return parts[parts.length - 1]
    }

    function dayStart(d) {
        return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime()
    }

    function sectionOf(ts, now) {
        const t = ts * 1000
        const today = dayStart(now)
        const day = 86400000
        if (t >= today)
            return "Today"
        if (t >= today - day)
            return "Yesterday"
        if (t >= today - 7 * day)
            return "Previous 7 Days"
        if (t >= today - 30 * day)
            return "Previous 30 Days"
        const d = new Date(t)
        if (d.getFullYear() === now.getFullYear())
            return d.toLocaleDateString(Qt.locale(), "MMMM")
        return String(d.getFullYear())
    }

    function shortDate(ts) {
        if (!ts)
            return ""
        const d = new Date(ts * 1000)
        const now = new Date()
        const today = dayStart(now)
        if (d.getTime() >= today)
            return d.toLocaleTimeString(Qt.locale(), Qt.locale().timeFormat(Locale.ShortFormat).replace(/[:.]ss/, ""))
        if (d.getTime() >= today - 86400000)
            return "Yesterday"
        if (d.getTime() >= today - 6 * 86400000)
            return d.toLocaleDateString(Qt.locale(), "dddd")
        return d.toLocaleDateString(Qt.locale(), Locale.ShortFormat)
    }

    function esc(s) {
        return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
    }

    function mark(text) {
        let out = esc(text)
        const terms = query.trim().split(/\s+/).filter(function (t) { return t.length > 0 })
        for (const t of terms) {
            const re = new RegExp("(" + esc(t).replace(/[.*+?^${}()|[\]\\]/g, "\\$&") + ")", "ig")
            out = out.replace(re, "<b><font color=\"" + Look.accentText + "\">$1</font></b>")
        }
        return out
    }

    function build(all, f, q, res, sortKey, group) {
        const out = []
        if (q !== "") {
            if (res) {
                const m = {}
                for (const n of all)
                    m[n.id] = n
                for (const r of res)
                    if (m[r.id])
                        out.push({ kind: "note", note: m[r.id], match: r.match })
            } else {
                const lq = q.toLowerCase()
                for (const n of all)
                    if (n.folder !== ".trash" && (n.title.toLowerCase().indexOf(lq) >= 0 || n.snippet.toLowerCase().indexOf(lq) >= 0))
                        out.push({ kind: "note", note: n, match: "" })
            }
            return out
        }
        const trash = f === ".trash"
        let list = all.filter(function (n) { return f === "*" ? n.folder !== ".trash" : n.folder === f })
        const key = trash ? "deleted" : sortKey === "created" ? "created" : "modified"
        if (sortKey === "title" && !trash)
            list.sort(function (a, b) { return a.title.localeCompare(b.title, undefined, { numeric: true, sensitivity: "base" }) || b.modified - a.modified })
        else
            list.sort(function (a, b) { return (b[key] || 0) - (a[key] || 0) })
        const now = new Date()
        if (!trash) {
            const pinned = list.filter(function (n) { return n.pinned })
            if (pinned.length) {
                out.push({ kind: "section", label: "Pinned" })
                for (const n of pinned)
                    out.push({ kind: "note", note: n })
                list = list.filter(function (n) { return !n.pinned })
                if (list.length && !(group && sortKey !== "title"))
                    out.push({ kind: "section", label: "Notes" })
            }
        }
        let last = ""
        for (const n of list) {
            if (group && (sortKey !== "title" || trash)) {
                const s = sectionOf(n[key] || n.modified, now)
                if (s !== last) {
                    out.push({ kind: "section", label: s })
                    last = s
                }
            }
            out.push({ kind: "note", note: n })
        }
        return out
    }

    function say(msg, bad, actionText, action) {
        toast.bad = !!bad
        toast.text = msg
        toast.actionText = actionText || ""
        toastAction = action || null
        toast.shown = true
        toastTimer.interval = action ? 7000 : 4500
        toastTimer.restart()
    }

    function boot(j) {
        notes = j.notes || []
        folders = j.folders || []
        dir = j.dir || ""
        attachDir = j.attachments || ""
        stamp = j.stamp || ""
        const c = j.config || {}
        if (["modified", "created", "title"].indexOf(c.sort) >= 0)
            sort = c.sort
        if (c.group === false)
            grouped = false
        if (c.sidebar === false)
            sidebarWanted = false
        if (typeof c.folder === "string" && (c.folder === "*" || c.folder === "" || folders.some(function (f) { return f.id === c.folder })))
            folder = c.folder
        ready = true
        const first = rows.find(function (r) { return r.kind === "note" })
        const pages = pendingPage
        pendingPage = []
        if (pages.length) {
            for (const p of pages)
                handlePage(p)
        } else if (first) {
            select(first.note.id)
        }
        win.lastPurge = Date.now()
    }

    function reload(cb) {
        reloading = true
        Backend.call("list", {}, function (j, err) {
            reloading = false
            if (!j) {
                say(err, true)
                return
            }
            notes = j.notes || []
            folders = j.folders || []
            dir = j.dir || dir
            attachDir = j.attachments || attachDir
            stamp = j.stamp || ""
            if (folder !== "*" && folder !== "" && folder !== ".trash" && !folders.some(function (f) { return f.id === folder }))
                folder = "*"
            if (cb)
                cb()
        })
    }

    function afterExternal() {
        if (!selected)
            return
        const n = noteById(selected)
        if (!n) {
            if (!editor.dirty && !saving) {
                editor.clear()
                selected = ""
            }
            return
        }
        if (n.mtime !== editor.mtime && !editor.dirty && !saving && editor.noteId === n.id) {
            const pos = editor.area.cursorPosition
            const y = editor.scrollY
            Backend.call("read", { id: n.id }, function (j) {
                if (!j || selected !== n.id || editor.dirty)
                    return
                editor.load(j)
                editor.modified = n.modified
                editor.area.cursorPosition = Math.min(pos, editor.area.length)
                editor.scrollY = y
            })
        }
    }

    function setConfig(o) {
        Backend.call("config", o, null)
    }

    function pickFolder(id) {
        if (query !== "")
            list.search.text = ""
        folder = id
        if (id !== "*" && id !== ".trash")
            lastFolder = id
        setConfig({ folder: id === ".trash" ? "*" : id })
        if (current && current.folder !== id && id !== "*") {
            const first = rows.find(function (r) { return r.kind === "note" })
            select(first ? first.note.id : "")
        } else if (!current) {
            const first = rows.find(function (r) { return r.kind === "note" })
            if (first)
                select(first.note.id)
        }
    }

    function setQuery(t) {
        if (t === query)
            return
        query = t
        if (t.trim() === "") {
            results = null
            return
        }
        searchTimer.restart()
    }

    function runSearch() {
        const q = query
        const seq = ++searchSeq
        Backend.call("search", { q: q, scope: folder === ".trash" ? ".trash" : null }, function (j) {
            if (seq !== searchSeq || q !== query)
                return
            results = j ? j.results : []
        })
    }

    function openNoteView(id) {
        select(id)
        if (compact)
            editingMobile = true
    }

    function openFirst() {
        const first = rows.find(function (r) { return r.kind === "note" })
        if (first) {
            openNoteView(first.note.id)
            focusEditor()
        }
    }

    function select(id) {
        if (id === selected && (id === "" || editor.noteId === id))
            return
        const prev = selected
        saveNow(function () { discardIfEmpty(prev) })
        selected = id
        if (!id) {
            editor.clear()
            return
        }
        Backend.call("read", { id: id }, function (j, err) {
            if (selected !== id)
                return
            if (!j) {
                editor.clear()
                say(err, true)
                return
            }
            show(j)
        })
    }

    function show(j) {
        editor.load(j)
        const trash = j.id.indexOf(".trash/") === 0
        editor.readOnly = trash
        editor.banner = trash ? "Notes in Recently Deleted are removed after " + 30 + " days. Recover this note to edit it." : !j.rich ? "This note has tables or HTML, so it opens as Markdown text. Everything you type is kept as written." : ""
        editor.bannerAction = trash ? "Recover" : ""
        if (query !== "")
            editor.reveal(query)
    }

    function discardIfEmpty(id) {
        if (!id || !fresh[id])
            return
        const f = Object.assign({}, fresh)
        delete f[id]
        fresh = f
        const n = noteById(id)
        if (n && n.empty) {
            Backend.call("discard", { id: id }, function (j) {
                if (j && j.removed)
                    notes = notes.filter(function (x) { return x.id !== id })
            })
        }
    }

    function replaceNote(oldId, s) {
        let found = false
        const out = notes.map(function (n) {
            if (n.id === oldId) {
                found = true
                return s
            }
            return n
        })
        if (!found)
            out.push(s)
        notes = out
        if (oldId !== s.id && fresh[oldId]) {
            const f = Object.assign({}, fresh)
            delete f[oldId]
            f[s.id] = true
            fresh = f
        }
    }

    function saveNow(cb) {
        if (!editor.hasNote || editor.readOnly || !editor.dirty) {
            if (cb)
                cb()
            return
        }
        if (saving) {
            saveAgain = true
            if (cb)
                saveDone.push(cb)
            return
        }
        const md = editor.markdown()
        editor.dirty = false
        if (md === editor.lastSaved) {
            if (cb)
                cb()
            return
        }
        const id = editor.noteId
        saving = true
        Backend.call("save", { id: id, body: md, raw: !editor.rich, mtime: editor.mtime }, function (j, err) {
            saving = false
            if (!j) {
                editor.dirty = true
                say("Couldn’t save the note: " + err, true)
            } else {
                if (editor.noteId === id) {
                    editor.lastSaved = md
                    editor.noteId = j.id
                    editor.mtime = j.mtime
                    editor.modified = j.modified
                }
                replaceNote(id, j)
                if (selected === id)
                    selected = j.id
                if (j.conflict)
                    say("This note was also changed somewhere else. That version is kept as a separate note.")
            }
            if (cb)
                cb()
            const waiting = saveDone
            saveDone = []
            if (saveAgain) {
                saveAgain = false
                saveNow(function () { for (const w of waiting) w() })
            } else {
                for (const w of waiting)
                    w()
            }
        })
    }
    property var saveDone: []

    function newNote(body, quick) {
        saveNow()
        if (query !== "")
            list.search.text = ""
        const f = folder === "*" || folder === ".trash" ? (folders.some(function (x) { return x.id === lastFolder }) ? lastFolder : "") : folder
        Backend.call("create", { folder: f, quick: !!quick, body: body || "" }, function (j, err) {
            if (!j) {
                say(err, true)
                return
            }
            notes = notes.concat([j])
            if (!body) {
                const fr = Object.assign({}, fresh)
                fr[j.id] = true
                fresh = fr
            }
            if (folder === ".trash")
                folder = "*"
            const prev = selected
            selected = j.id
            discardIfEmpty(prev)
            Backend.call("read", { id: j.id }, function (r) {
                if (!r || selected !== j.id)
                    return
                show(r)
                if (!body) {
                    KwickText.setStyle(editor.area.textDocument, 0, 0, "title", Look.bodySize)
                    editor.lastSaved = editor.markdown()
                    editor.dirty = false
                }
                focusEditor(!body)
                list.positionOn(j.id)
            })
        })
    }

    function focusEditor(start) {
        if (!editor.hasNote)
            return
        if (start)
            editor.focusStart()
        else
            editor.area.forceActiveFocus()
    }

    function neighbor(id) {
        const ids = rows.filter(function (r) { return r.kind === "note" }).map(function (r) { return r.note.id })
        const i = ids.indexOf(id)
        if (i < 0)
            return ""
        return ids[i + 1] || ids[i - 1] || ""
    }

    function deleteNote(id) {
        const n = noteById(id)
        if (!n)
            return
        if (n.folder === ".trash") {
            sheet.ask({ title: "Delete “" + n.title + "” now?", body: "It will be deleted right away. You can’t undo this.", confirm: "Delete", danger: true, accept: function () { doDelete(id) } })
            return
        }
        doDelete(id)
    }

    function doDelete(id) {
        const next = neighbor(id)
        const was = noteById(id)
        const go = function () {
            const real = selected === id || editor.noteId === id ? editor.noteId : id
            Backend.call("delete", { id: real }, function (j, err) {
                if (!j) {
                    say(err, true)
                    return
                }
                notes = notes.filter(function (x) { return x.id !== real })
                if (!j.removed)
                    notes = notes.concat([j])
                if (selected === real || selected === id) {
                    editor.clear()
                    selected = ""
                    select(next)
                }
                if (j.removed)
                    say("The note was deleted.")
                else if (!(was && was.empty))
                    say("Moved to Recently Deleted.", false, "Undo", function () { restore(j.id, true) })
            })
        }
        if (editor.noteId === id && editor.dirty)
            saveNow(go)
        else
            go()
    }

    function restore(id, reselect) {
        Backend.call("restore", { id: id }, function (j, err) {
            if (!j) {
                say(err, true)
                return
            }
            replaceNote(id, j)
            if (reselect || selected === id) {
                if (folder === ".trash")
                    folder = j.folder
                selected = ""
                select(j.id)
            }
            if (!reselect)
                say("Recovered to " + folderName(j.folder) + ".")
        })
    }

    function moveNote(id, to) {
        const n = noteById(id)
        if (!n || n.folder === to)
            return
        const go = function () {
            const real = editor.noteId === id || selected === id ? (editor.noteId || id) : id
            Backend.call("move", { id: real, folder: to }, function (j, err) {
                if (!j) {
                    say(err, true)
                    return
                }
                if (j.removed) {
                    notes = notes.filter(function (x) { return x.id !== real })
                    return
                }
                replaceNote(real, j)
                if (selected === real) {
                    selected = ""
                    select(j.id)
                }
                say("Moved to " + folderName(j.folder) + ".")
            })
        }
        if (editor.noteId === id && editor.dirty)
            saveNow(go)
        else
            go()
    }

    function pin(id, on) {
        saveNow(function () {
            const real = editor.noteId === id ? editor.noteId : id
            Backend.call("pin", { id: real, on: on }, function (j, err) {
                if (!j) {
                    say(err, true)
                    return
                }
                replaceNote(real, j)
                if (editor.noteId === j.id)
                    editor.mtime = j.mtime
            })
        })
    }

    function duplicate(id) {
        saveNow(function () {
            Backend.call("duplicate", { id: editor.noteId === id ? editor.noteId : id }, function (j, err) {
                if (!j) {
                    say(err, true)
                    return
                }
                notes = notes.concat([j])
                select(j.id)
            })
        })
    }

    function newFolder(parent) {
        Backend.call("folder-create", { name: "New Folder", parent: parent || "" }, function (j, err) {
            if (!j) {
                say(err, true)
                return
            }
            reload(function () {
                pickFolder(j.id)
                sidebar.renaming = j.id
            })
        })
    }

    function renameFolder(id, name) {
        name = String(name || "").trim()
        if (!name || name === folderName(id))
            return
        saveNow(function () {
            Backend.call("folder-rename", { id: id, name: name }, function (j, err) {
                if (!j) {
                    say(err, true)
                    return
                }
                const swap = function (x) { return x === id || x.indexOf(id + "/") === 0 ? j.id + x.slice(id.length) : x }
                if (folder === id || folder.indexOf(id + "/") === 0)
                    folder = swap(folder)
                const sel = selected
                reload(function () {
                    if (sel && (sel.indexOf(id + "/") === 0)) {
                        selected = ""
                        select(swap(sel))
                    }
                })
            })
        })
    }

    function deleteFolder(id) {
        const n = counts[id] || 0
        sheet.ask({ title: "Delete the folder “" + folderName(id) + "”?", body: n ? "Its " + (n === 1 ? "note moves" : n + " notes move") + " to Recently Deleted, where you can recover " + (n === 1 ? "it" : "them") + " for 30 days." : "The folder is empty.", confirm: "Delete", danger: true, accept: function () {
            saveNow(function () {
                Backend.call("folder-delete", { id: id }, function (j, err) {
                    if (!j) {
                        say(err, true)
                        return
                    }
                    if (folder === id || folder.indexOf(id + "/") === 0)
                        folder = "*"
                    if (selected.indexOf(id + "/") === 0) {
                        editor.clear()
                        selected = ""
                    }
                    reload()
                    if (j.kept)
                        say("Notes moved to Recently Deleted. Other files in the folder were left in place.")
                })
            })
        } })
    }

    function emptyTrash() {
        const n = counts[".trash"] || 0
        sheet.ask({ title: "Delete " + (n === 1 ? "1 note" : n + " notes") + " in Recently Deleted?", body: "They will be deleted right away. You can’t undo this.", confirm: "Delete", danger: true, accept: function () {
            Backend.call("empty-trash", {}, function () {
                if (inTrash) {
                    editor.clear()
                    selected = ""
                }
                reload()
            })
        } })
    }

    function dropOnFolder(id) {
        const n = dragProxy.note
        if (!n)
            return
        if (id === ".trash")
            doDelete(n.id)
        else
            moveNote(n.id, id)
    }

    function prepareDrag(note, item, x, y) {
        dragProxy.note = note
        const p = item.mapToItem(win.contentItem, x, y)
        dragProxy.x = p.x - 14
        dragProxy.y = p.y - 14
    }

    function dragging(on) {
        dragProxy.active = on
    }

    function endDrag() {
        if (dragProxy.Drag.active)
            dragProxy.Drag.drop()
        dragProxy.active = false
    }

    function folderMenu(it, item, x, y) {
        const items = []
        if (it.id === ".trash") {
            items.push({ text: "Empty Recently Deleted", glyph: "trash", danger: true, enabled: (counts[".trash"] || 0) > 0, act: emptyTrash })
        } else {
            items.push({ text: "New Note", glyph: "compose", act: function () { pickFolder(it.id); newNote() } })
            if (it.id !== "*")
                items.push({ text: it.id === "" ? "New Folder" : "New Folder Inside", glyph: "folderplus", act: function () { newFolder(it.id) } })
            if (it.id !== "*" && it.id !== "") {
                items.push({ separator: true })
                items.push({ text: "Rename Folder", act: function () { sidebar.renaming = it.id } })
                items.push({ text: "Delete Folder", glyph: "trash", danger: true, act: function () { deleteFolder(it.id) } })
            }
            items.push({ separator: true })
            items.push({ text: "Show in Files", glyph: "reveal", act: function () { Backend.call("share", { kind: "open", path: it.id === "*" || it.id === "" ? dir : dir + "/" + it.id }) } })
        }
        menu.items = items
        menu.show(item, x, y)
    }

    function moveItems(n) {
        const out = []
        if (n.folder !== "")
            out.push({ text: "Notes", glyph: "folder", act: function () { moveNote(n.id, "") } })
        for (const f of folders)
            if (f.id !== n.folder)
                out.push({ text: (f.depth ? " ".repeat(f.depth) : "") + f.name, glyph: "folder", act: function () { moveNote(n.id, f.id) } })
        out.push({ separator: true })
        out.push({ text: "New Folder…", glyph: "folderplus", act: function () {
            Backend.call("folder-create", { name: "New Folder", parent: "" }, function (j) {
                if (!j)
                    return
                reload(function () {
                    moveNote(n.id, j.id)
                    sidebar.renaming = j.id
                })
            })
        } })
        return out
    }

    function exportItems(n) {
        return [
            { text: "Markdown…", act: function () { exportAs(n, "md") } },
            { text: "PDF…", act: function () { exportAs(n, "pdf") } },
            { text: "Plain Text…", act: function () { exportAs(n, "txt") } }
        ]
    }

    function shareItems(n) {
        return [
            { text: "Copy as Markdown", glyph: "copy", act: function () { copyNote(n, "markdown") } },
            { text: "Copy as Plain Text", glyph: "text", act: function () { copyNote(n, "text") } },
            { separator: true },
            { text: "Send Nearby…", glyph: "nearby", act: function () { sendNearby(n) } },
            { text: "Email…", glyph: "mail", act: function () { email(n) } },
            { separator: true },
            { text: "Export", glyph: "export", sub: exportItems(n) },
            { text: "Show in Files", glyph: "reveal", act: function () { Backend.call("share", { kind: "reveal", path: dir + "/" + n.id }) } }
        ]
    }

    function noteMenu(n, item, x, y) {
        if (!n)
            return
        let items
        if (n.folder === ".trash") {
            items = [
                { text: "Recover", glyph: "restore", act: function () { restore(n.id) } },
                { text: "Move to", glyph: "move", sub: moveItems(n) },
                { separator: true },
                { text: "Delete Now…", glyph: "trash", danger: true, act: function () { deleteNote(n.id) } }
            ]
        } else {
            items = [
                { text: n.pinned ? "Unpin Note" : "Pin Note", glyph: n.pinned ? "unpin" : "pin", act: function () { pin(n.id, !n.pinned) } },
                { text: "Move to", glyph: "move", sub: moveItems(n) },
                { text: "Duplicate", glyph: "duplicate", shortcut: "Ctrl+D", act: function () { duplicate(n.id) } },
                { separator: true },
                { text: "Share", glyph: "share", sub: shareItems(n) },
                { text: "Export", glyph: "export", sub: exportItems(n) },
                { separator: true },
                { text: "Delete", glyph: "trash", danger: true, act: function () { deleteNote(n.id) } }
            ]
        }
        menu.items = items
        menu.show(item, x, y)
    }

    function sortMenu(item, x, y) {
        menu.items = [
            { header: "Sort By" },
            { text: "Date Edited", checked: sort === "modified", act: function () { sort = "modified"; setConfig({ sort: sort }) } },
            { text: "Date Created", checked: sort === "created", act: function () { sort = "created"; setConfig({ sort: sort }) } },
            { text: "Title", checked: sort === "title", act: function () { sort = "title"; setConfig({ sort: sort }) } },
            { separator: true },
            { text: "Group By Date", checked: grouped, act: function () { grouped = !grouped; setConfig({ group: grouped }) } }
        ]
        menu.show(item, x, y)
    }

    function styleMenu(item, x, y) {
        const f = editor.fmt
        const st = f.style || "body"
        menu.items = [
            { text: "Title", checked: st === "title", shortcut: "Ctrl+Shift+T", act: function () { editor.setStyle("title") } },
            { text: "Heading", checked: st === "heading", shortcut: "Ctrl+Shift+H", act: function () { editor.setStyle("heading") } },
            { text: "Subheading", checked: st === "subheading", shortcut: "Ctrl+Shift+J", act: function () { editor.setStyle("subheading") } },
            { text: "Body", checked: st === "body", shortcut: "Ctrl+Shift+B", act: function () { editor.setStyle("body") } },
            { text: "Monostyled", checked: st === "mono", shortcut: "Ctrl+Shift+M", act: function () { editor.setStyle("mono") } },
            { separator: true },
            { text: "Bulleted List", checked: st === "bullet", shortcut: "Ctrl+Shift+7", act: function () { editor.setStyle("bullet") } },
            { text: "Numbered List", checked: st === "number", shortcut: "Ctrl+Shift+9", act: function () { editor.setStyle("number") } },
            { text: "Checklist", checked: st === "check", shortcut: "Ctrl+Shift+L", act: function () { editor.setStyle("check") } },
            { separator: true },
            { text: "Bold", checked: !!f.bold, shortcut: "Ctrl+B", act: function () { editor.toggle("bold") } },
            { text: "Italic", checked: !!f.italic, shortcut: "Ctrl+I", act: function () { editor.toggle("italic") } },
            { text: "Underline", checked: !!f.underline, shortcut: "Ctrl+U", act: function () { editor.toggle("underline") } },
            { text: "Strikethrough", checked: !!f.strike, shortcut: "Ctrl+Shift+X", act: function () { editor.toggle("strike") } },
            { text: "Code", checked: !!f.mono, act: function () { editor.toggle("mono") } },
            { separator: true },
            { text: "Indent", shortcut: "Ctrl+]", act: function () { editor.indent(1) } },
            { text: "Outdent", shortcut: "Ctrl+[", act: function () { editor.indent(-1) } }
        ]
        menu.show(item, x, y)
    }

    function moreMenu(item, x, y) {
        const items = []
        if (editorHeader.tight) {
            items.push({ text: "Attach a Photo or File…", glyph: "attach", enabled: editor.hasNote && !editor.readOnly, act: function () { openDlg.open() } })
            items.push({ text: "Add Link…", glyph: "link", shortcut: "Ctrl+K", enabled: editor.canFormat, act: askLink })
            if (current)
                items.push({ text: "Share", glyph: "share", sub: shareItems(current) })
            items.push({ separator: true })
        }
        if (current && !inTrash) {
            items.push({ text: current.pinned ? "Unpin Note" : "Pin Note", glyph: current.pinned ? "unpin" : "pin", act: function () { pin(current.id, !current.pinned) } })
            items.push({ text: "Move to", glyph: "move", sub: moveItems(current) })
            items.push({ text: "Duplicate", glyph: "duplicate", shortcut: "Ctrl+D", act: function () { duplicate(current.id) } })
            items.push({ text: "Export", glyph: "export", sub: exportItems(current) })
            items.push({ separator: true })
        }
        items.push({ text: "New Folder", glyph: "folderplus", shortcut: "Ctrl+Shift+N", act: function () { newFolder("") } })
        items.push({ text: "Empty Recently Deleted…", glyph: "trash", enabled: (counts[".trash"] || 0) > 0, act: emptyTrash })
        items.push({ separator: true })
        items.push({ text: "Show Notes Folder", glyph: "reveal", act: function () { Backend.call("share", { kind: "open", path: dir }) } })
        items.push({ text: "Change Notes Folder…", act: function () {
            folderDlg.currentFolder = "file://" + dir
            folderDlg.open()
        } })
        menu.items = items
        menu.show(item, x, y)
    }

    function shareMenu(item, x, y) {
        if (!current)
            return
        menu.items = shareItems(current)
        menu.show(item, x, y)
    }

    function copyNote(n, kind) {
        saveNow(function () {
            Backend.call("text", { id: editor.noteId === n.id ? editor.noteId : n.id }, function (j, err) {
                if (!j) {
                    say(err, true)
                    return
                }
                KwickText.copyText(kind === "markdown" ? j.markdown : j.text)
                say(kind === "markdown" ? "Copied as Markdown." : "Copied as plain text.")
            })
        })
    }

    function sendNearby(n) {
        saveNow(function () {
            Backend.call("temp-export", { id: n.id, format: "md", title: n.title }, function (j, err) {
                if (!j) {
                    say(err, true)
                    return
                }
                Backend.call("share", { kind: "nearby", path: j.path }, function (r) {
                    if (!r || !r.ok)
                        say("Send Nearby isn’t available.", true)
                })
            })
        })
    }

    function email(n) {
        saveNow(function () {
            Backend.call("text", { id: n.id }, function (j, err) {
                if (!j) {
                    say(err, true)
                    return
                }
                Backend.call("share", { kind: "mail", title: n.title, text: j.text }, function (r) {
                    if (!r || !r.ok)
                        say("No email app is set up.", true)
                })
            })
        })
    }

    function exportAs(n, fmt) {
        saveNow(function () {
            saveDlg.note = n
            saveDlg.fmt = fmt
            saveDlg.nameFilters = fmt === "md" ? ["Markdown (*.md)"] : fmt === "pdf" ? ["PDF (*.pdf)"] : ["Plain text (*.txt)"]
            saveDlg.defaultSuffix = fmt
            saveDlg.currentFolder = StandardPaths.writableLocation(StandardPaths.DocumentsLocation)
            saveDlg.selectedFile = StandardPaths.writableLocation(StandardPaths.DocumentsLocation) + "/" + encodeURIComponent(n.title.replace(/[\/\\:*?"<>|]/g, " ").trim() || "Note") + "." + fmt
            saveDlg.open()
        })
    }

    function pathOf(url) {
        return decodeURIComponent(String(url).replace(/^file:\/\//, ""))
    }

    function finishExport(path) {
        say("Exported “" + path.split("/").pop() + "”.", false, "Show", function () { Backend.call("share", { kind: "reveal", path: path }) })
    }

    function doExport(url) {
        const n = saveDlg.note
        const fmt = saveDlg.fmt
        const path = pathOf(url)
        if (fmt === "pdf") {
            const go = function () {
                if (KwickText.exportPdf(editor.area.textDocument, path, n.title, editor.base, { font: Look.sans }))
                    finishExport(path)
                else
                    say("The PDF couldn’t be written.", true)
            }
            if (editor.noteId === n.id) {
                go()
            } else {
                selected = ""
                select(n.id)
                pdfAfterLoad.path = path
                pdfAfterLoad.id = n.id
                pdfAfterLoad.start()
            }
            return
        }
        Backend.call("export", { id: n.id, format: fmt, path: path }, function (j, err) {
            if (!j)
                say(err, true)
            else
                finishExport(j.path)
        })
    }

    function attachFiles(urls, position) {
        if (!editor.hasNote || editor.readOnly)
            return
        let pos = position
        const id = editor.noteId
        for (const u of urls) {
            Backend.call("attach", { id: id, path: String(u) }, function (j, err) {
                if (!j) {
                    say(err, true)
                    return
                }
                if (editor.noteId !== id)
                    return
                if (j.image)
                    editor.insertImage(j.name, pos)
                else
                    editor.insertFileLink(j.name, j.title, pos)
                pos = -1
            })
        }
    }

    function pasteImage(position) {
        const name = KwickText.saveClipboardImage(attachDir)
        if (!name) {
            say("The image couldn’t be pasted.", true)
            return
        }
        const id = editor.noteId
        Backend.call("attached", { id: id, name: name }, function (j) {
            if (j && editor.noteId === id)
                editor.insertImage(j.name, position)
        })
    }

    function askLink() {
        if (!editor.canFormat)
            return
        const cur = editor.linkHere()
        if (cur.href !== undefined)
            editor.area.select(cur.start, cur.end)
        const selText = editor.area.selectedText
        sheet.ask({
            title: cur.href !== undefined ? "Edit Link" : "Add Link",
            fields: [{ id: "url", label: "Link", value: cur.href || "", placeholder: "https://" }, { id: "text", label: "Text", value: cur.text || selText, placeholder: "Text to show" }],
            confirm: "OK",
            alt: cur.href !== undefined ? "Remove" : "",
            altAccept: function () {
                editor.area.select(cur.start, cur.end)
                editor.link("", "")
            },
            accept: function (v) {
                let url = String(v.url || "").trim()
                if (!url)
                    return
                if (!/^[a-z][a-z0-9+.-]*:/i.test(url))
                    url = (/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(url) ? "mailto:" : "https://") + url
                if (cur.href !== undefined)
                    editor.area.select(cur.start, cur.end)
                editor.area.forceActiveFocus()
                editor.link(url, String(v.text || "").trim())
            }
        })
    }

    function handlePage(page) {
        if (!ready) {
            pendingPage = pendingPage.concat([page])
            return
        }
        if (page === "quick") {
            if (folder !== "*" && folder !== "")
                folder = "*"
            newNote("", true)
        } else if (page === "new") {
            newNote()
        } else if (page.indexOf("search:") === 0) {
            list.search.text = page.slice(7)
            list.search.input.forceActiveFocus()
        } else if (page.indexOf("open:") === 0) {
            const path = page.slice(5)
            if (dir && path.indexOf(dir + "/") === 0 && /\.md$/i.test(path)) {
                const id = path.slice(dir.length + 1)
                reload(function () {
                    if (noteById(id)) {
                        const n = noteById(id)
                        folder = n.folder === ".trash" ? ".trash" : "*"
                        select(id)
                        list.positionOn(id)
                    }
                })
            } else {
                importFile(path)
            }
        }
    }

    function importFile(path) {
        const req = new XMLHttpRequest()
        req.open("GET", "file://" + encodeURI(path), false)
        try {
            req.send()
        } catch (e) {
            say("That file couldn’t be opened.", true)
            return
        }
        const text = req.responseText
        if (!text || !text.trim()) {
            say("That file is empty.", true)
            return
        }
        newNote(text.replace(/^---\n[\s\S]*?\n---\n/, ""))
        say("Imported a copy of “" + path.split("/").pop() + "” into Notes.")
    }

    Connections {
        target: typeof Platform !== "undefined" ? Platform : null
        function onActivated(page) {
            if (page !== "")
                win.handlePage(page)
            Platform.activate(win)
        }
    }

    Connections {
        target: Backend
        function onRestarted() { win.reload() }
    }

    onClosing: function (close) {
        rememberSize()
        if (editor.dirty || saving) {
            close.accepted = false
            saveNow(function () {
                discardIfEmpty(selected)
                Qt.callLater(Qt.quit)
            })
            return
        }
        if (selected && fresh[selected]) {
            close.accepted = false
            discardIfEmpty(selected)
            quitTimer.start()
        }
    }

    Timer { id: quitTimer; interval: 250; onTriggered: Qt.quit() }
    Timer { id: saveTimer; interval: 600; onTriggered: win.saveNow() }
    Timer { id: searchTimer; interval: 90; onTriggered: win.runSearch() }
    Timer {
        id: pdfAfterLoad
        property string path
        property string id
        interval: 120
        repeat: true
        property int tries: 0
        onTriggered: {
            if (editor.noteId === id && !editor.loading) {
                stop()
                tries = 0
                if (KwickText.exportPdf(editor.area.textDocument, path, win.current ? win.current.title : "", editor.base, { font: Look.sans }))
                    win.finishExport(path)
                return
            }
            if (++tries > 30) {
                stop()
                tries = 0
            }
        }
    }
    function checkExternal() {
        if (!win.ready || win.saving || Backend.busy)
            return
        Backend.call("state", {}, function (j) {
            if (j && j.stamp && j.stamp !== win.stamp && !win.saving)
                win.reload(win.afterExternal)
        })
        if (Date.now() - win.lastPurge > 6 * 3600 * 1000) {
            win.lastPurge = Date.now()
            Backend.call("purge", {}, null)
        }
    }

    Connections {
        target: Qt.application
        function onStateChanged() {
            if (Qt.application.state === Qt.ApplicationActive)
                win.checkExternal()
        }
    }

    Timer {
        interval: 2000
        running: win.ready && Qt.application.state === Qt.ApplicationActive
        repeat: true
        onTriggered: win.checkExternal()
    }

    Component.onCompleted: {
        Qt.application.domain = "notes.kwickos.org"
        const maxed = fitWindow()
        if (maxed || Touch.tablet)
            showMaximized()
        else
            visible = true
        sized = true
        const args = Qt.application.arguments
        for (let i = 0; i < args.length - 1; i++)
            if (args[i] === "--page" && args[i + 1] !== "")
                pendingPage = pendingPage.concat([args[i + 1]])
        Backend.call("appearance", {}, function (j) { if (j) Look.apply(j) })
        Backend.call("init", {}, function (j, err) {
            if (!j) {
                ready = true
                say(err || "Notes couldn’t open your notes folder.", true)
                return
            }
            boot(j)
        })
    }

    Shortcut { sequences: [StandardKey.New]; onActivated: win.newNote() }
    Shortcut { sequence: "Ctrl+Shift+N"; onActivated: win.newFolder("") }
    Shortcut { sequences: [StandardKey.Find, "Ctrl+Alt+F"]; onActivated: { list.search.input.forceActiveFocus(); list.search.input.selectAll() } }
    Shortcut { sequence: "Ctrl+D"; enabled: !!win.current && !win.inTrash; onActivated: win.duplicate(win.selected) }
    Shortcut { sequence: "Ctrl+P"; enabled: !!win.current; onActivated: win.exportAs(win.current, "pdf") }
    Shortcut { sequence: "Ctrl+Alt+S"; onActivated: win.toggleSidebar() }
    Shortcut { sequence: "Escape"; enabled: win.drawerOpen && sidebar.renaming === sidebar.none; onActivated: win.sidebarDrawer = false }
    Shortcut { sequence: "Ctrl+K"; enabled: !editor.area.activeFocus && editor.canFormat; onActivated: win.askLink() }
    Shortcut { sequences: ["Ctrl+Delete"]; enabled: !!win.current && !editor.area.activeFocus; onActivated: win.deleteNote(win.selected) }
    Shortcut { sequences: [StandardKey.Quit, "Ctrl+W"]; onActivated: win.close() }
    Shortcut { sequence: "Ctrl+1"; onActivated: win.pickFolder("*") }

    onSidebarWantedChanged: setConfig({ sidebar: sidebarWanted })

    component HeaderBar: Rectangle {
        color: Look.gnu ? Look.header : "transparent"
        Rectangle { visible: !Look.win; anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Look.headerStroke }
    }

    Rectangle {
        anchors.fill: parent
        color: Look.window

        RowLayout {
            anchors.fill: parent
            spacing: 0

            Item {
                visible: win.sidebarShown
                Layout.fillHeight: true
                Layout.preferredWidth: Look.sidebarWidth
            }

            Rectangle {
                id: card
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.topMargin: Look.win ? 6 : 0
                color: Look.win ? Look.editorBg : "transparent"
                radius: Look.win ? 8 : 0
                border.width: Look.win ? 1 : 0
                border.color: Look.editorStroke
                Rectangle { visible: Look.win; anchors.right: parent.right; anchors.top: parent.top; width: 10; height: parent.height; color: parent.color }
                Rectangle { visible: Look.win; anchors.left: parent.left; anchors.bottom: parent.bottom; height: 10; width: parent.width; color: parent.color }

                Item {
                    id: cardBody
                    anchors.fill: parent
                    anchors.leftMargin: Look.win ? 1 : 0
                    anchors.topMargin: Look.win ? 1 : 0
                    clip: true

                    NoteList {
                        id: list
                        app: win
                        visible: !win.compact || !win.editingMobile || edgeSwipe.active
                        x: 0
                        y: 0
                        width: win.compact ? cardBody.width : Math.max(240, Math.min(Look.listWidth, card.width * 0.36))
                        height: cardBody.height
                        color: Look.win ? Look.window : Look.listBg
                    }

                    Rectangle {
                        anchors.fill: list
                        z: 1
                        visible: win.compact && edgeSwipe.active
                        color: Qt.rgba(0, 0, 0, Look.light ? 0.14 : 0.28)
                        opacity: 1 - edgeSwipe.progress
                    }

                    Rectangle {
                        id: editorPane
                        z: 2
                        visible: !win.compact || win.editingMobile
                        x: win.compact ? edgeSwipe.offset : list.width
                        y: 0
                        width: win.compact ? cardBody.width : Math.max(0, cardBody.width - list.width)
                        height: cardBody.height
                        color: Look.editorBg

                        Rectangle {
                            visible: win.compact && edgeSwipe.active
                            x: -1
                            width: 1
                            height: parent.height
                            color: Look.line
                        }

                        ColumnLayout {
                            anchors.fill: parent
                            spacing: 0

                        HeaderBar {
                            id: editorHeader
                            readonly property real toolW: Touch.hit(Look.mac ? 32 : Look.win ? 36 : 34)
                            readonly property bool tight: win.compact || width < toolW * 8 + (Look.mac ? 10 : 0) + (Look.win ? 2 : 4) * 7 + 36
                            Layout.fillWidth: true
                            Layout.preferredHeight: Math.max(Look.headerHeight, Touch.hit(44) + 8)
                            color: Look.gnu ? Look.header : Look.editorBg
                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: win.compact ? 6 : 10
                                anchors.rightMargin: win.compact ? 8 : 10
                                spacing: win.compact ? 2 : (Look.win ? 2 : 4)

                                Rectangle {
                                    visible: win.compact
                                    implicitWidth: Math.max(Touch.hit(32), mobNotesRow.implicitWidth + 12)
                                    implicitHeight: Touch.hit(32)
                                    radius: 8
                                    color: mobNotesBack.pressed ? Look.pressed : mobNotesBack.containsMouse ? Look.hover : "transparent"
                                    RowLayout {
                                        id: mobNotesRow
                                        anchors.centerIn: parent
                                        spacing: 2
                                        Text { text: "‹"; color: Look.accentText; font.family: Look.sans; font.pixelSize: 22 }
                                        Text { text: "Notes"; color: Look.accentText; font.family: Look.sans; font.pixelSize: 14; font.weight: Font.Medium }
                                    }
                                    MouseArea { id: mobNotesBack; anchors.fill: parent; hoverEnabled: true; onClicked: win.editingMobile = false }
                                }

                                ToolBtn {
                                    visible: Look.mac && win.wide
                                    glyph: "compose"
                                    tip: "New Note (Ctrl+N)"
                                    onClicked: win.newNote()
                                }
                                Rectangle { visible: Look.mac && win.wide; implicitWidth: 1; implicitHeight: 18; color: Look.line; Layout.leftMargin: 4; Layout.rightMargin: 4 }
                                ToolBtn {
                                    id: styleBtn
                                    visible: !(win.compact && win.inTrash)
                                    glyph: "style"
                                    glyphSize: 20
                                    menu: true
                                    tip: "Format"
                                    enabled: editor.canFormat
                                    onClicked: win.styleMenu(styleBtn, 0, styleBtn.height + 4)
                                }
                                Repeater {
                                    model: Look.win && editorHeader.width > 700 ? [{ k: "bold", l: "B" }, { k: "italic", l: "I" }, { k: "underline", l: "U" }, { k: "strike", l: "S" }] : []
                                    delegate: ToolBtn {
                                        id: fb
                                        required property var modelData
                                        label: " "
                                        on: !!editor.fmt[modelData.k]
                                        enabled: editor.canFormat
                                        tip: { const t = { bold: "Bold (Ctrl+B)", italic: "Italic (Ctrl+I)", underline: "Underline (Ctrl+U)", strike: "Strikethrough (Ctrl+Shift+X)" }; return t[modelData.k] }
                                        onClicked: editor.toggle(modelData.k)
                                        Text {
                                            anchors.centerIn: parent
                                            text: fb.modelData.l
                                            color: Look.text
                                            font.family: Look.sans
                                            font.pixelSize: 15
                                            font.bold: fb.modelData.k === "bold"
                                            font.italic: fb.modelData.k === "italic"
                                            font.underline: fb.modelData.k === "underline"
                                            font.strikeout: fb.modelData.k === "strike"
                                        }
                                    }
                                }
                                ToolBtn {
                                    visible: Look.win && editorHeader.width > 600
                                    glyph: "bullets"
                                    tip: "Bulleted List"
                                    on: editor.fmt.style === "bullet"
                                    enabled: editor.canFormat
                                    onClicked: editor.setStyle("bullet")
                                }
                                ToolBtn {
                                    visible: Look.win && editorHeader.width > 600
                                    glyph: "numbers"
                                    tip: "Numbered List"
                                    on: editor.fmt.style === "number"
                                    enabled: editor.canFormat
                                    onClicked: editor.setStyle("number")
                                }
                                ToolBtn {
                                    visible: !(win.compact && win.inTrash)
                                    glyph: "checklist"
                                    tip: "Checklist (Ctrl+Shift+L)"
                                    on: editor.fmt.style === "check"
                                    enabled: editor.canFormat
                                    onClicked: editor.setStyle("check")
                                }
                                ToolBtn {
                                    visible: !editorHeader.tight
                                    glyph: "attach"
                                    tip: "Attach a Photo or File"
                                    enabled: editor.hasNote && !editor.readOnly
                                    onClicked: openDlg.open()
                                }
                                ToolBtn {
                                    visible: !editorHeader.tight
                                    glyph: "link"
                                    tip: "Add Link (Ctrl+K)"
                                    on: !!editor.fmt.link
                                    enabled: editor.canFormat
                                    onClicked: win.askLink()
                                }
                                Item { Layout.fillWidth: true }
                                ToolBtn {
                                    visible: win.inTrash
                                    glyph: "restore"
                                    tip: "Recover"
                                    onClicked: win.restore(win.selected)
                                }
                                ToolBtn {
                                    visible: !!win.current && !win.inTrash && !editorHeader.tight
                                    glyph: win.current && win.current.pinned ? "unpin" : "pin"
                                    tip: win.current && win.current.pinned ? "Unpin" : "Pin"
                                    onClicked: win.pin(win.selected, !win.current.pinned)
                                }
                                ToolBtn {
                                    id: shareBtn
                                    visible: !editorHeader.tight
                                    glyph: "share"
                                    tip: "Share"
                                    enabled: !!win.current
                                    onClicked: win.shareMenu(shareBtn, 0, shareBtn.height + 4)
                                }
                                ToolBtn {
                                    glyph: "trash"
                                    tip: win.inTrash ? "Delete Now" : "Delete"
                                    enabled: !!win.current
                                    onClicked: win.deleteNote(win.selected)
                                }
                                ToolBtn {
                                    id: moreBtn
                                    glyph: Look.gnu ? "menu" : "more"
                                    tip: "More"
                                    onClicked: win.moreMenu(moreBtn, moreBtn.width - menu.minWidth, moreBtn.height + 4)
                                }
                            }
                        }

                        Editor {
                            id: editor
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            onEdited: saveTimer.restart()
                            onFilesDropped: function (urls, position) { win.attachFiles(urls, position) }
                            onPasteFiles: function (paths, position) { win.attachFiles(paths, position) }
                            onPasteImage: function (position) { win.pasteImage(position) }
                            onBannerClicked: win.restore(win.selected)
                            onLinkRequested: win.askLink()
                            onLeave: list.focusList()
                            onContextMenu: function (x, y) {
                                const sel = editor.area.selectionStart !== editor.area.selectionEnd
                                const items = [
                                    { text: "Cut", enabled: sel && !editor.readOnly, shortcut: "Ctrl+X", act: function () { editor.area.cut() } },
                                    { text: "Copy", enabled: sel, shortcut: "Ctrl+C", act: function () { editor.area.copy() } },
                                    { text: "Paste", enabled: !editor.readOnly, shortcut: "Ctrl+V", act: function () { if (!editor.paste()) editor.area.paste() } },
                                    { text: "Select All", shortcut: "Ctrl+A", act: function () { editor.area.selectAll() } },
                                    { separator: true },
                                    { text: "Undo", enabled: editor.area.canUndo, shortcut: "Ctrl+Z", act: function () { editor.area.undo() } },
                                    { text: "Redo", enabled: editor.area.canRedo, shortcut: "Ctrl+Shift+Z", act: function () { editor.area.redo() } }
                                ]
                                if (editor.canFormat) {
                                    items.push({ separator: true })
                                    items.push({ text: editor.fmt.link ? "Edit Link…" : "Add Link…", glyph: "link", shortcut: "Ctrl+K", act: win.askLink })
                                    if (editor.fmt.link)
                                        items.push({ text: "Open Link", act: function () { Qt.openUrlExternally(editor.fmt.link) } })
                                    items.push({ text: "Format", glyph: "style", sub: [
                                        { text: "Bold", checked: !!editor.fmt.bold, act: function () { editor.toggle("bold") } },
                                        { text: "Italic", checked: !!editor.fmt.italic, act: function () { editor.toggle("italic") } },
                                        { text: "Underline", checked: !!editor.fmt.underline, act: function () { editor.toggle("underline") } },
                                        { text: "Strikethrough", checked: !!editor.fmt.strike, act: function () { editor.toggle("strike") } },
                                        { text: "Code", checked: !!editor.fmt.mono, act: function () { editor.toggle("mono") } },
                                        { separator: true },
                                        { text: "Title", checked: editor.fmt.style === "title", act: function () { editor.setStyle("title") } },
                                        { text: "Heading", checked: editor.fmt.style === "heading", act: function () { editor.setStyle("heading") } },
                                        { text: "Subheading", checked: editor.fmt.style === "subheading", act: function () { editor.setStyle("subheading") } },
                                        { text: "Body", checked: editor.fmt.style === "body", act: function () { editor.setStyle("body") } },
                                        { text: "Monostyled", checked: editor.fmt.style === "mono", act: function () { editor.setStyle("mono") } }
                                    ] })
                                    items.push({ text: "Checklist", glyph: "checklist", checked: editor.fmt.style === "check", act: function () { editor.setStyle("check") } })
                                }
                                menu.items = items
                                menu.show(editor, x, y)
                            }
                        }
                        }
                    }
                }
            }
        }

        SwipeBack {
            id: edgeSwipe
            visible: win.compact && win.editingMobile
            span: cardBody.width
            efficient: win.efficient
            onTriggered: win.editingMobile = false
        }

        Rectangle {
            visible: win.compact && !win.editingMobile && win.folder !== ".trash"
            z: 4
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            anchors.rightMargin: 20
            anchors.bottomMargin: 20 + Math.max(Touch.homeInset, Touch.keyboardInset(Screen.devicePixelRatio, win.height))
            width: 56
            height: 56
            radius: 28
            scale: fabArea.pressed ? 0.92 : 1.0
            Behavior on scale { NumberAnimation { duration: 90; easing.type: Easing.OutCubic } }
            color: fabArea.pressed ? Look.accentText : Look.accent
            border.width: 1
            border.color: Qt.rgba(0, 0, 0, 0.16)
            Glyph { anchors.centerIn: parent; name: "compose"; size: 22; stroke: 2; color: Look.onAccent }
            MouseArea {
                id: fabArea
                anchors.fill: parent
                onClicked: {
                    win.newNote()
                    win.editingMobile = true
                }
            }
        }

        Item {
            id: sideLayer
            anchors.fill: parent
            z: 5
            Rectangle {
                anchors.fill: parent
                visible: opacity > 0
                opacity: win.drawerOpen ? 1 : 0
                color: Qt.rgba(0, 0, 0, Look.light ? 0.18 : 0.4)
                Behavior on opacity { NumberAnimation { duration: Touch.navMs(win.efficient, false); easing.type: Easing.OutCubic } }
                MouseArea { anchors.fill: parent; onClicked: win.sidebarDrawer = false }
            }
            Sidebar {
                id: sidebar
                z: 1
                visible: win.sidebarShown || x > -width
                x: win.sidebarShown || win.drawerOpen ? 0 : -width
                width: Look.sidebarWidth
                height: sideLayer.height
                app: win
                Behavior on x { enabled: !win.sidebarDocked; NumberAnimation { duration: Touch.navMs(win.efficient, false); easing.type: Easing.OutCubic } }
                Rectangle {
                    visible: Look.win && !win.sidebarDocked
                    anchors.right: parent.right
                    width: 1
                    height: parent.height
                    color: Look.line
                    z: 2
                }
            }
        }
    }

    Rectangle {
        id: dragProxy
        property var note: null
        property bool active: false
        parent: win.contentItem
        z: 50
        visible: active
        width: Math.min(260, dragText.implicitWidth + 40)
        height: 30
        radius: 15
        color: Look.popup
        border.width: 1
        border.color: Look.popupStroke
        Drag.active: active
        Drag.keys: ["kwick-note"]
        Drag.hotSpot.x: 14
        Drag.hotSpot.y: 14
        Row {
            anchors.centerIn: parent
            spacing: 6
            Glyph { name: "notes"; size: 14; color: Look.accentText; anchors.verticalCenter: parent.verticalCenter }
            Text {
                id: dragText
                anchors.verticalCenter: parent.verticalCenter
                text: dragProxy.note ? dragProxy.note.title : ""
                color: Look.text
                font.family: Look.sans
                font.pixelSize: 12
                elide: Text.ElideRight
                width: Math.min(implicitWidth, 200)
            }
        }
    }

    PopMenu { id: menu }
    Sheet { id: sheet }

    FileDialog {
        id: saveDlg
        property var note: null
        property string fmt: "md"
        title: "Export Note"
        fileMode: FileDialog.SaveFile
        onAccepted: win.doExport(selectedFile)
    }

    FileDialog {
        id: openDlg
        title: "Attach Photos or Files"
        fileMode: FileDialog.OpenFiles
        currentFolder: StandardPaths.writableLocation(StandardPaths.PicturesLocation)
        nameFilters: ["Images (*.png *.jpg *.jpeg *.gif *.webp *.svg *.bmp *.avif)", "All files (*)"]
        onAccepted: win.attachFiles(selectedFiles, editor.area.cursorPosition)
    }

    FolderDialog {
        id: folderDlg
        title: "Choose a Folder for Notes"
        onAccepted: {
            const path = win.pathOf(selectedFolder)
            win.saveNow(function () {
                Backend.call("config", { dir: path }, function (j, err) {
                    if (!j) {
                        win.say(err, true)
                        return
                    }
                    editor.clear()
                    win.selected = ""
                    win.folder = "*"
                    Backend.call("init", {}, function (k) {
                        if (k) {
                            win.boot(k)
                            win.say("Notes now uses " + win.prettyDir + ".")
                        }
                    })
                })
            })
        }
    }

    Rectangle {
        id: toast
        property bool shown: false
        property bool bad: false
        property string text
        property string actionText
        z: 60
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: shown ? 22 + Touch.homeInset : -height - 10
        width: Math.min(win.width - 60, toastRow.implicitWidth + 32)
        height: Touch.hit(38)
        radius: Look.win ? 6 : 19
        color: Look.light ? "#2c2c2e" : "#f2f2f7"
        opacity: shown ? 1 : 0
        Behavior on anchors.bottomMargin { NumberAnimation { duration: 220; easing.type: Easing.OutCubic } }
        Behavior on opacity { NumberAnimation { duration: 180 } }
        RowLayout {
            id: toastRow
            anchors.centerIn: parent
            spacing: 10
            Glyph { visible: toast.bad; name: "warning"; size: 16; stroke: 2; color: Look.bad }
            Text {
                text: toast.text
                color: Look.light ? "#ffffff" : "#1d1d1f"
                font.family: Look.sans
                font.pixelSize: 13
                elide: Text.ElideRight
                Layout.maximumWidth: win.width - 200
            }
            Text {
                visible: toast.actionText !== ""
                text: toast.actionText
                color: Look.light ? "#ffd60a" : "#b07f00"
                font.family: Look.sans
                font.pixelSize: 13
                font.weight: Font.Bold
                MouseArea {
                    anchors.fill: parent
                    anchors.margins: -8
                    cursorShape: Qt.PointingHandCursor
                    onClicked: {
                        toast.shown = false
                        const a = win.toastAction
                        win.toastAction = null
                        if (a)
                            a()
                    }
                }
            }
        }
        Timer { id: toastTimer; interval: 4500; onTriggered: toast.shown = false }
    }
}
