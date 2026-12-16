using System;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

public partial class ReadingList : Window
{
    static readonly string[] Titles = ["Salt and Stars", "The Long Crossing", "A Quiet Island",
        "Paper Moons", "North of June", "The Last Orchard", "Wild Harbour", "Blue Hour"];
    static readonly string[] Authors = ["Ada Reed", "Evan Grey", "Lina Park", "James Bell",
        "Mina Hart", "Owen Lee", "Ria Moss", "Leo Wells"];
    static readonly Brush[] Covers = new[] { "#1B645B", "#934839", "#344B79", "#6E426D" }
        .Select(hex => new SolidColorBrush((Color)ColorConverter.ConvertFromString(hex))).ToArray();

    sealed class Book(int id)
    {
        public int Number => id + 1;
        public string Title => Titles[id % Titles.Length];
        public string Author => Authors[id % Authors.Length];
        public Brush Color => Covers[id % Covers.Length];
        public bool Read { get; set; } = id % 4 == 0;
        public string Status => Read ? "Read" : "To read";
    }

    readonly Book[] library = Enumerable.Range(0, 10000).Select(i => new Book(i)).ToArray();
    int finished;

    [STAThread]
    public static void Main() => new Application().Run(new ReadingList());

    public ReadingList()
    {
        InitializeComponent();
        finished = library.Count(book => book.Read);
        Search.TextChanged += (_, _) => UpdateList();
        foreach (RadioButton tab in Tabs.Children)
            tab.Checked += (_, _) => UpdateList();
        UpdateList();
        Loaded += (_, _) =>
        {
            Width = ActualWidth;
            Height = ActualHeight;
            SizeToContent = SizeToContent.Manual;
            Page.Width = Page.Height = double.NaN;
        };
    }

    void UpdateList()
    {
        string query = Search.Text.Trim();
        bool? read = Finished.IsChecked == true ? true : Pending.IsChecked == true ? false : null;
        Books.ItemsSource = read == null && query.Length == 0 ? library : library.Where(book =>
            (read == null || book.Read == read) && (query.Length == 0 ||
             book.Title.Contains(query, StringComparison.OrdinalIgnoreCase) ||
             book.Author.Contains(query, StringComparison.OrdinalIgnoreCase))).ToArray();
        Count.Text = $"{finished} read";
        Empty.Visibility = Books.Items.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        if (Books.Items.Count > 0)
            Books.ScrollIntoView(Books.Items[0]);
    }

    void Toggle(object sender, RoutedEventArgs e)
    {
        var book = (Book)((Button)sender).DataContext;
        book.Read = !book.Read;
        finished += book.Read ? 1 : -1;
        Count.Text = $"{finished} read";
        if (Finished.IsChecked == true || Pending.IsChecked == true)
            UpdateList();
        else
            Books.Items.Refresh();
    }
}
