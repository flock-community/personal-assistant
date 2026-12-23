function run(argv) {
    var args = JSON.parse(argv[0]);
    var app = Application("Things3");
    var t = app.toDos.byId(args.id);
    t.status = "canceled";
    return JSON.stringify({ ok: true });
}
