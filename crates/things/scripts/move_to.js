function run(argv) {
    var args = JSON.parse(argv[0]);
    var app = Application("Things3");
    var t = app.toDos.byId(args.id);
    if (args.list) {
        app.move(t, { to: app.lists.byName(args.list) });
    } else if (args.project_id) {
        app.move(t, { to: app.projects.byId(args.project_id) });
    }
    return JSON.stringify({ ok: true });
}
