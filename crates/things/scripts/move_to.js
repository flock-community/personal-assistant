function run(argv) {
    var args = JSON.parse(argv[0]);
    var app = Application("Things3");
    var t = app.toDos.byId(args.id);
    if (args.list) {
        moveToList(t, args.list);
    } else if (args.project_id) {
        var project = app.projects.byId(args.project_id);
        project.id();
        t.project = project;
    }
    return JSON.stringify({ ok: true });
}
