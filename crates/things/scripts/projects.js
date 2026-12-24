function run(argv) {
    var app = Application("Things3");
    return JSON.stringify(readProjects(app.projects));
}
