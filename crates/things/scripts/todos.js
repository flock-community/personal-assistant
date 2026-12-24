function run(argv) {
    var args = JSON.parse(argv[0]);
    var app = Application("Things3");
    var todos;
    if (args.project_id) {
        todos = readToDos(app.projects.byId(args.project_id).toDos);
    } else if (args.area_id) {
        todos = readToDos(app.areas.byId(args.area_id).toDos);
    } else {
        todos = readToDos(app.tags.byName(args.tag).toDos).filter(function(t) { return t.status === "open"; });
    }
    return JSON.stringify(todos);
}
