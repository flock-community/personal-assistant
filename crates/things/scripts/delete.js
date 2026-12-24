function run(argv) {
    var args = JSON.parse(argv[0]);
    var app = Application("Things3");
    var t = app.toDos.byId(args.id);
    var status = t.status();
    // Things answers "not found" for the delete of a to-do in the Logbook. Reopening takes it out of there.
    if (status !== "open") t.status = "open";
    try {
        app.delete(t);
    } catch (e) {
        if (status !== "open") t.status = status;
        throw e;
    }
    return JSON.stringify({ ok: true });
}
