function run(argv) {
    var args = JSON.parse(argv[0]);
    var app = Application("Things3");
    var todos;
    if (args.project_id) {
        todos = app.projects.byId(args.project_id).toDos();
    } else if (args.area_id) {
        todos = app.areas.byId(args.area_id).toDos();
    } else if (args.tag) {
        todos = app.tags.byName(args.tag).toDos.whose({status: {_equals: "open"}})();
    } else {
        todos = app.toDos();
    }
    return JSON.stringify(todos.map(function(t) { return serializeToDo(t); }));
}
