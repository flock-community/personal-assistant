function run(argv) {
    var args = JSON.parse(argv[0]);
    var app = Application("Things3");
    if (args.area_id) app.areas.byId(args.area_id).id();
    var props = { name: args.title };
    if (args.notes) props.notes = args.notes;
    if (args.tags && args.tags.length > 0) props.tagNames = args.tags.join(",");
    if (args.deadline) props.dueDate = new Date(args.deadline + "T00:00:00");
    var t = app.ToDo(props);
    if (args.project_id) {
        app.projects.byId(args.project_id).toDos.push(t);
    } else {
        app.toDos.push(t);
    }
    placeNew(app, t, args);
    return JSON.stringify(serializeToDo(t));
}
