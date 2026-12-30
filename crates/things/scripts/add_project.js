function run(argv) {
    var args = JSON.parse(argv[0]);
    var app = Application("Things3");
    if (args.area_id) app.areas.byId(args.area_id).id();
    var props = { name: args.title };
    if (args.notes) props.notes = args.notes;
    if (args.tags && args.tags.length > 0) props.tagNames = args.tags.join(",");
    if (args.deadline) props.dueDate = new Date(args.deadline + "T00:00:00");
    var p = app.Project(props);
    app.projects.push(p);
    placeNew(app, p, args);
    return JSON.stringify(serializeProject(p));
}
