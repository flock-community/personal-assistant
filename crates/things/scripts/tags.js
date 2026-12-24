function run(argv) {
    var app = Application("Things3");
    var tags = app.tags();
    return JSON.stringify(tags.map(function(t) { return t.name(); }));
}
