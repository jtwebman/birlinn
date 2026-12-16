// Build with MSVC from an x64 developer shell. See ../build.md.
#define UNICODE
#define _UNICODE
#define NOMINMAX
#include <windows.h>
#include <commctrl.h>
#include <algorithm>
#include <string>
#include <vector>

namespace {
constexpr COLORREF paper = RGB(248, 250, 249), ink = RGB(17, 47, 57), teal = RGB(7, 89, 79);
constexpr COLORREF covers[] = {RGB(27, 100, 91), RGB(147, 72, 57), RGB(52, 75, 121), RGB(110, 66, 109)};
constexpr auto rowHeight = 80;
constexpr const wchar_t* titles[] = {L"Salt and Stars", L"The Long Crossing", L"A Quiet Island",
    L"Paper Moons", L"North of June", L"The Last Orchard", L"Wild Harbour", L"Blue Hour"};
constexpr const wchar_t* authors[] = {L"Ada Reed", L"Evan Grey", L"Lina Park", L"James Bell",
    L"Mina Hart", L"Owen Lee", L"Ria Moss", L"Leo Wells"};
constexpr const wchar_t* labels[] = {L"All", L"To read", L"Finished"};
struct Book {
    const wchar_t* title;
    const wchar_t* author;
    bool read;
};
std::vector<Book> library;
std::vector<int> visible;
int filter = 0, finished = 0;
HWND search, tabs[3], list, count, empty;
HFONT heading, title, body, numberFont;
HBRUSH background;

HFONT font(int size, int weight) {
    return CreateFontW(-size, 0, 0, 0, weight, FALSE, FALSE, FALSE, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, DEFAULT_PITCH, L"Segoe UI");
}

void fill(HDC dc, RECT rect, COLORREF color) {
    SetDCBrushColor(dc, color);
    FillRect(dc, &rect, static_cast<HBRUSH>(GetStockObject(DC_BRUSH)));
}

void text(HDC dc, RECT rect, HFONT face, COLORREF color, const wchar_t* value, UINT align = DT_LEFT) {
    auto old = SelectObject(dc, face);
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, color);
    DrawTextW(dc, value, -1, &rect, align | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
    SelectObject(dc, old);
}

void draw(const DRAWITEMSTRUCT& item) {
    auto dc = item.hDC;
    auto rect = item.rcItem;
    if (item.CtlType == ODT_BUTTON) {
        bool active = item.hwndItem == tabs[filter];
        fill(dc, rect, active ? teal : RGB(226, 238, 233));
        text(dc, rect, body, active ? RGB(255, 255, 255) : ink, labels[item.CtlID - 10], DT_CENTER);
    } else if (item.itemID < visible.size()) {
        int id = visible[item.itemID];
        auto& book = library[id];
        fill(dc, rect, paper);
        LONG y = rect.top;
        RECT cover{4, y + 11, 50, y + 69};
        fill(dc, cover, covers[id % 4]);
        fill(dc, {4, y + 11, 9, y + 69}, ink);
        text(dc, cover, numberFont, RGB(255, 255, 255), std::to_wstring(id + 1).c_str(), DT_CENTER);
        text(dc, {64, y + 15, rect.right - 88, y + 42}, title, ink, book.title);
        text(dc, {64, y + 42, rect.right - 88, y + 64}, body, RGB(83, 104, 114), book.author);
        rect.right -= 6;
        text(dc, rect, body, teal, book.read ? L"Read" : L"To read", DT_RIGHT);
    }
    if (item.itemState & ODS_FOCUS) DrawFocusRect(dc, &rect);
}

void update(bool reset = true) {
    std::wstring query(GetWindowTextLengthW(search) + 1, L'\0');
    query.resize(GetWindowTextW(search, query.data(), static_cast<int>(query.size())));
    auto first = query.find_first_not_of(L" \t");
    if (first == std::wstring::npos) query.clear();
    else query = query.substr(first, query.find_last_not_of(L" \t") - first + 1);
    auto matches = [&](const wchar_t* value) {
        return FindStringOrdinal(FIND_FROMSTART, value, -1, query.c_str(), -1, TRUE) >= 0;
    };
    visible.clear();
    for (int i = 0; i < static_cast<int>(library.size()); ++i) {
        auto& book = library[i];
        if (filter && book.read != (filter == 2)) continue;
        if (query.empty() || matches(book.title) || matches(book.author)) visible.push_back(i);
    }
    SetWindowTextW(count, (std::to_wstring(finished) + L" read").c_str());
    SendMessageW(list, LB_SETCOUNT, visible.size(), 0);
    if (reset) {
        SendMessageW(list, LB_SETCURSEL, static_cast<WPARAM>(-1), 0);
        SendMessageW(list, LB_SETTOPINDEX, 0, 0);
    }
    ShowWindow(list, visible.empty() ? SW_HIDE : SW_SHOWNA);
    ShowWindow(empty, visible.empty() ? SW_SHOWNA : SW_HIDE);
    InvalidateRect(list, nullptr, TRUE);
    for (auto tab : tabs) InvalidateRect(tab, nullptr, TRUE);
}

LRESULT CALLBACK listProc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR, DWORD_PTR) {
    if (msg == WM_LBUTTONUP || (msg == WM_KEYDOWN && (wp == VK_SPACE || wp == VK_RETURN))) {
        auto selected = SendMessageW(hwnd, LB_GETCURSEL, 0, 0);
        auto result = DefSubclassProc(hwnd, msg, wp, lp);
        if (selected != LB_ERR && static_cast<size_t>(selected) < visible.size()) {
            auto& book = library[visible[selected]];
            book.read = !book.read;
            finished += book.read ? 1 : -1;
            update(false);
        }
        return result;
    }
    return DefSubclassProc(hwnd, msg, wp, lp);
}

LRESULT CALLBACK windowProc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    switch (msg) {
    case WM_CREATE: {
        auto control = [&](const wchar_t* type, const wchar_t* label, DWORD style, int id, HFONT face) {
            auto child = CreateWindowW(type, label, WS_VISIBLE | WS_CHILD | style, 0, 0, 0, 0,
                hwnd, reinterpret_cast<HMENU>(static_cast<INT_PTR>(id)), GetModuleHandleW(nullptr), nullptr);
            SendMessageW(child, WM_SETFONT, reinterpret_cast<WPARAM>(face), TRUE);
            return child;
        };
        control(L"STATIC", L"Reading list", SS_CENTERIMAGE, 1, heading);
        count = control(L"STATIC", L"", SS_RIGHT | SS_CENTERIMAGE, 2, title);
        search = control(L"EDIT", L"", WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL, 3, title);
        SendMessageW(search, EM_SETCUEBANNER, TRUE, reinterpret_cast<LPARAM>(L"Search books"));
        SendMessageW(search, EM_SETMARGINS, EC_LEFTMARGIN, 12);
        for (int i = 0; i < 3; ++i)
            tabs[i] = control(L"BUTTON", labels[i], BS_OWNERDRAW | WS_TABSTOP, 10 + i, body);
        empty = control(L"STATIC", L"No matching books", SS_CENTERIMAGE, 4, title);
        list = control(L"LISTBOX", L"", LBS_OWNERDRAWFIXED | LBS_NODATA | LBS_NOINTEGRALHEIGHT |
            WS_VSCROLL | WS_TABSTOP, 5, body);
        SendMessageW(list, LB_SETITEMHEIGHT, 0, rowHeight);
        SetWindowSubclass(list, listProc, 1, 0);
        update();
        return 0;
    }
    case WM_GETMINMAXINFO:
        reinterpret_cast<MINMAXINFO*>(lp)->ptMinTrackSize = {420, 420};
        return 0;
    case WM_SIZE: {
        if (wp == SIZE_MINIMIZED) return 0;
        int width = LOWORD(lp), step = (width - 32) / 3;
        MoveWindow(GetDlgItem(hwnd, 1), 20, 0, width - 176, 68, TRUE);
        MoveWindow(count, width - 154, 0, 134, 68, TRUE);
        MoveWindow(search, 20, 68, width - 40, 50, TRUE);
        for (int i = 0; i < 3; ++i) MoveWindow(tabs[i], 20 + step * i, 130, step - 8, 48, TRUE);
        MoveWindow(empty, 20, 190, width - 40, 60, TRUE);
        MoveWindow(list, 20, 190, width - 40, HIWORD(lp) - 190, TRUE);
        return 0;
    }
    case WM_COMMAND:
        if (LOWORD(wp) == 3 && HIWORD(wp) == EN_CHANGE && list) update();
        if (LOWORD(wp) >= 10 && LOWORD(wp) <= 12 && HIWORD(wp) == BN_CLICKED) {
            filter = LOWORD(wp) - 10;
            update();
        }
        return 0;
    case WM_CTLCOLORLISTBOX:
    case WM_CTLCOLORSTATIC:
        SetBkColor(reinterpret_cast<HDC>(wp), paper);
        SetTextColor(reinterpret_cast<HDC>(wp), reinterpret_cast<HWND>(lp) == count ? teal : ink);
        return reinterpret_cast<LRESULT>(background);
    case WM_MEASUREITEM:
        reinterpret_cast<MEASUREITEMSTRUCT*>(lp)->itemHeight = rowHeight;
        return TRUE;
    case WM_DRAWITEM:
        draw(*reinterpret_cast<DRAWITEMSTRUCT*>(lp));
        return TRUE;
    case WM_DESTROY:
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcW(hwnd, msg, wp, lp);
}
} // namespace

int WINAPI wWinMain(HINSTANCE instance, HINSTANCE, PWSTR, int show) {
    SetProcessDPIAware();
    heading = font(28, FW_BOLD);
    title = font(17, FW_SEMIBOLD);
    body = font(15, FW_NORMAL);
    numberFont = font(12, FW_SEMIBOLD);
    background = CreateSolidBrush(paper);
    library.reserve(10000);
    visible.reserve(10000);
    for (int i = 0; i < 10000; ++i) {
        library.push_back({titles[i % 8], authors[i % 8], i % 4 == 0});
        if (library.back().read) ++finished;
    }
    WNDCLASSW wc{};
    wc.lpfnWndProc = windowProc;
    wc.hInstance = instance;
    wc.hCursor = LoadCursorW(nullptr, IDC_ARROW);
    wc.hbrBackground = background;
    wc.lpszClassName = L"ReadingList";
    if (!RegisterClassW(&wc)) return 1;
    RECT size{0, 0, 680, 760};
    AdjustWindowRect(&size, WS_OVERLAPPEDWINDOW, FALSE);
    auto hwnd = CreateWindowW(wc.lpszClassName, L"Reading list", WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
        CW_USEDEFAULT, CW_USEDEFAULT, size.right - size.left, size.bottom - size.top,
        nullptr, nullptr, instance, nullptr);
    if (!hwnd) return 1;
    ShowWindow(hwnd, show);
    UpdateWindow(hwnd);
    MSG msg{};
    while (GetMessageW(&msg, nullptr, 0, 0) > 0) {
        if (msg.message == WM_KEYDOWN && msg.wParam == VK_TAB && IsDialogMessageW(hwnd, &msg)) continue;
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    for (auto face : {heading, title, body, numberFont}) DeleteObject(face);
    DeleteObject(background);
    return 0;
}
