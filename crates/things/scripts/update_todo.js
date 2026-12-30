function run(argv) {
    var args = JSON.parse(argv[0]);
    var app = Application("Things3");
    var t = app.toDos.byId(args.id);
    if (args.title !== undefined) t.name = args.title;
    if (args.notes !== undefined) t.notes = args.notes;
    if (args.deadline !== undefined) {
        if (args.deadline) {
            t.dueDate = new Date(args.deadline + "T00:00:00");
        } else {
            app.delete(t.dueDate);
        }
    }
    if (args.tags !== undefined) {
        t.tagNames = args.tags.join(",");
    }
    if (args.when !== undefined) placeWhen(app, t, args.when);
    return JSON.stringify(serializeToDo(t));
}
