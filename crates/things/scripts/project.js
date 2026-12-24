function run(argv) {
    var args = JSON.parse(argv[0]);
    var app = Application("Things3");
    var p = app.projects.byId(args.id);
    return JSON.stringify(serializeProject(p));
}
