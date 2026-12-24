function run(argv) {
    var app = Application("Things3");
    var projects = app.projects();
    return JSON.stringify(projects.map(function(p) { return serializeProject(p); }));
}
