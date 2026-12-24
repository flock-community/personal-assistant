function run(argv) {
    var args = JSON.parse(argv[0]);
    var app = Application("Things3");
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
    if (args.when) {
        var when = args.when;
        if (when === "today") {
            app.schedule(t, { for: new Date() });
        } else if (when === "tomorrow") {
            var tomorrow = new Date();
            tomorrow.setDate(tomorrow.getDate() + 1);
            app.schedule(t, { for: tomorrow });
        } else if (when === "evening") {
            app.schedule(t, { for: new Date() });
        } else if (when === "someday") {
            app.move(t, { to: app.lists.byName("Someday") });
        } else if (when === "anytime") {
            app.move(t, { to: app.lists.byName("Anytime") });
        } else {
            app.schedule(t, { for: new Date(when + "T00:00:00") });
        }
    }
    if (args.area_id) {
        app.move(t, { to: app.areas.byId(args.area_id) });
    }
    return JSON.stringify(serializeToDo(t));
}
