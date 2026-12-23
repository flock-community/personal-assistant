function run(argv) {
    var args = JSON.parse(argv[0]);
    var app = Application("Things3");
    var t = app.toDos.byId(args.id);
    app.complete(t);
    return JSON.stringify({ ok: true });
}
