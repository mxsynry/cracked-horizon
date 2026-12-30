// SPDX-License-Identifier: LGPL-3.0-or-later
#import "HorizonVanillaHome.h"
#import "LauncherMenuViewController.h"
#import "LauncherNavigationController.h"
#import "LauncherPreferencesViewController.h"
#import "LauncherProfilesViewController.h"
#import "PLProfiles.h"
#import "authenticator/BaseAuthenticator.h"

NSArray<NSString *> *HorizonVanillaReleases(void) {
    NSURL *url = [NSBundle.mainBundle URLForResource:@"vanilla-releases" withExtension:@"txt"];
    NSString *catalog = url ? [NSString stringWithContentsOfURL:url encoding:NSUTF8StringEncoding error:NULL] : nil;
    return [[catalog componentsSeparatedByCharactersInSet:NSCharacterSet.newlineCharacterSet]
        filteredArrayUsingPredicate:[NSPredicate predicateWithFormat:@"length > 0"]] ?: @[];
}

void HorizonVanillaOpenNative(UIViewController *presenter) {
    NSURL *home = [NSURL URLWithString:@"horizonoffline://home"];
    [UIApplication.sharedApplication openURL:home options:@{} completionHandler:^(BOOL opened) {
        if (opened || !presenter.viewIfLoaded.window) return;
        UIAlertController *alert = [UIAlertController alertControllerWithTitle:NSLocalizedString(@"Install Horizon Mobile", nil)
            message:NSLocalizedString(@"Install Horizon-Mobile-iOS-unsigned.ipa from Install-Horizon-iOS.zip to play without JIT.", nil)
            preferredStyle:UIAlertControllerStyleAlert];
        [alert addAction:[UIAlertAction actionWithTitle:NSLocalizedString(@"View releases", nil) style:UIAlertActionStyleDefault
            handler:^(UIAlertAction *action) {
                NSURL *releases = [NSURL URLWithString:@"https://github.com/mxsynry/cracked-horizon/releases"];
                [UIApplication.sharedApplication openURL:releases options:@{} completionHandler:nil];
            }]];
        [alert addAction:[UIAlertAction actionWithTitle:NSLocalizedString(@"Cancel", nil) style:UIAlertActionStyleCancel handler:nil]];
        [presenter presentViewController:alert animated:YES completion:nil];
    }];
}

static UIColor *RGB(unsigned color) {
    return [UIColor colorWithRed:((color >> 16) & 255) / 255.0
                            green:((color >> 8) & 255) / 255.0
                             blue:(color & 255) / 255.0 alpha:1];
}

static UIColor *Palette(unsigned light, unsigned dark) {
    return [UIColor colorWithDynamicProvider:^UIColor *(UITraitCollection *traits) {
        return RGB(traits.userInterfaceStyle == UIUserInterfaceStyleDark ? dark : light);
    }];
}

static UILabel *Label(NSString *style, UIColor *color, NSString *title) {
    UILabel *label = [UILabel new];
    label.font = [UIFont preferredFontForTextStyle:style];
    label.adjustsFontForContentSizeCategory = YES;
    label.textColor = color;
    label.numberOfLines = 0;
    label.text = title;
    return label;
}

@interface HorizonVanillaReleaseList : UITableViewController
@property(nonatomic, copy) NSArray<NSString *> *releases;
@end

@implementation HorizonVanillaReleaseList
- (NSInteger)tableView:(UITableView *)tableView numberOfRowsInSection:(NSInteger)section {
    return self.releases.count;
}

- (UITableViewCell *)tableView:(UITableView *)tableView cellForRowAtIndexPath:(NSIndexPath *)indexPath {
    UITableViewCell *cell = [tableView dequeueReusableCellWithIdentifier:@"release"];
    if (!cell) cell = [[UITableViewCell alloc] initWithStyle:UITableViewCellStyleDefault reuseIdentifier:@"release"];
    NSString *release = self.releases[indexPath.row];
    cell.textLabel.text = release;
    cell.textLabel.font = [UIFont preferredFontForTextStyle:UIFontTextStyleBody];
    cell.textLabel.adjustsFontForContentSizeCategory = YES;
    cell.accessoryType = [release isEqualToString:PLProfiles.current.selectedProfile[@"lastVersionId"]]
        ? UITableViewCellAccessoryCheckmark : UITableViewCellAccessoryNone;
    return cell;
}

- (void)tableView:(UITableView *)tableView didSelectRowAtIndexPath:(NSIndexPath *)indexPath {
    NSString *release = self.releases[indexPath.row];
    LauncherNavigationController *launcher = (LauncherNavigationController *)self.navigationController;
    NSURL *url = [NSURL URLWithString:[@"horizonvanilla://play/" stringByAppendingString:release]];
    if ([launcher selectVanillaURL:url]) [launcher popViewControllerAnimated:YES];
    else [tableView deselectRowAtIndexPath:indexPath animated:YES];
}
@end

@interface HorizonVanillaHome ()
@property(nonatomic, strong) UIButton *playButton;
@property(nonatomic, strong) UIButton *accountButton;
@property(nonatomic, strong) UILabel *profileLabel;
@property(nonatomic, strong) UILabel *statusLabel;
@property(nonatomic, strong) UIProgressView *progressView;
@end

@implementation HorizonVanillaHome
- (instancetype)init {
    self = [super init];
    if (self) self.title = NSLocalizedString(@"Play", nil);
    return self;
}

- (NSString *)imageName {
    return @"play.circle";
}

- (UIButton *)button:(NSString *)title icon:(NSString *)icon action:(SEL)action primary:(BOOL)primary {
    UIButton *button = [UIButton buttonWithType:UIButtonTypeSystem];
    button.tintColor = primary ? RGB(0x0d0e13) : UIColor.labelColor;
    button.backgroundColor = primary ? RGB(0x9a86ff) : Palette(0xffffff, 0x20222c);
    button.layer.cornerRadius = 14;
    button.contentHorizontalAlignment = primary ? UIControlContentHorizontalAlignmentCenter : UIControlContentHorizontalAlignmentLeading;
    button.contentEdgeInsets = UIEdgeInsetsMake(12, 16, 12, 16);
    button.titleEdgeInsets = UIEdgeInsetsMake(0, 4, 0, -4);
    button.titleLabel.font = [UIFont preferredFontForTextStyle:UIFontTextStyleHeadline];
    button.titleLabel.adjustsFontForContentSizeCategory = YES;
    button.titleLabel.numberOfLines = 0;
    [button setTitle:title forState:UIControlStateNormal];
    [button setImage:[UIImage systemImageNamed:icon] forState:UIControlStateNormal];
    [button.heightAnchor constraintGreaterThanOrEqualToConstant:50].active = YES;
    [button addTarget:self action:action forControlEvents:UIControlEventPrimaryActionTriggered];
    return button;
}

- (void)viewDidLoad {
    [super viewDidLoad];
    self.view.backgroundColor = Palette(0xf3f2fa, 0x0d0e13);
    UIScrollView *scroll = [UIScrollView new];
    scroll.contentInsetAdjustmentBehavior = UIScrollViewContentInsetAdjustmentNever;
    scroll.translatesAutoresizingMaskIntoConstraints = NO;
    [self.view addSubview:scroll];

    self.profileLabel = Label(UIFontTextStyleHeadline, UIColor.labelColor, nil);
    self.statusLabel = Label(UIFontTextStyleFootnote, UIColor.secondaryLabelColor, nil);
    self.progressView = [[UIProgressView alloc] initWithProgressViewStyle:UIProgressViewStyleDefault];
    self.progressView.progressTintColor = Palette(0x5037bc, 0x9a86ff);
    self.playButton = [self button:NSLocalizedString(@"Play", nil) icon:@"play.fill" action:@selector(play:) primary:YES];
    self.playButton.accessibilityIdentifier = @"vanilla.play";
    UIButton *versions = [self button:NSLocalizedString(@"Choose version", nil) icon:@"square.stack" action:@selector(chooseVersion) primary:NO];
    UILabel *heading = Label(UIFontTextStyleLargeTitle, UIColor.labelColor, NSLocalizedString(@"Vanilla Java", nil));
    heading.accessibilityTraits |= UIAccessibilityTraitHeader;

    UIStackView *hero = [[UIStackView alloc] initWithArrangedSubviews:@[heading, self.profileLabel,
        self.statusLabel, self.progressView, self.playButton, versions]];
    hero.axis = UILayoutConstraintAxisVertical;
    hero.spacing = 12;
    hero.layoutMarginsRelativeArrangement = YES;
    hero.directionalLayoutMargins = NSDirectionalEdgeInsetsMake(20, 20, 20, 20);
    hero.backgroundColor = Palette(0xe9e5fa, 0x181a22);
    hero.layer.cornerRadius = 22;

    self.accountButton = [self button:NSLocalizedString(@"Accounts", nil) icon:@"person.crop.circle" action:@selector(accounts:) primary:NO];
    UIButton *library = [self button:NSLocalizedString(@"Library", nil) icon:@"tray.full" action:@selector(library) primary:NO];
    UIButton *settings = [self button:NSLocalizedString(@"Settings", nil) icon:@"gearshape" action:@selector(settings) primary:NO];
    UIButton *native = [self button:NSLocalizedString(@"Play Horizon without JIT", nil) icon:@"bolt.slash" action:@selector(openNative) primary:NO];
    native.accessibilityIdentifier = @"vanilla.openNative";

    UIStackView *items = [[UIStackView alloc] initWithArrangedSubviews:@[hero, native, self.accountButton, library, settings]];
    items.translatesAutoresizingMaskIntoConstraints = NO;
    items.axis = UILayoutConstraintAxisVertical;
    items.spacing = 10;
    [scroll addSubview:items];
    UILayoutGuide *safe = self.view.safeAreaLayoutGuide;
    UILayoutGuide *frame = scroll.frameLayoutGuide;
    UILayoutGuide *content = scroll.contentLayoutGuide;
    NSLayoutConstraint *width = [items.widthAnchor constraintEqualToAnchor:frame.widthAnchor constant:-32];
    width.priority = UILayoutPriorityDefaultHigh;
    [NSLayoutConstraint activateConstraints:@[
        [scroll.topAnchor constraintEqualToAnchor:safe.topAnchor],
        [scroll.leadingAnchor constraintEqualToAnchor:safe.leadingAnchor],
        [scroll.trailingAnchor constraintEqualToAnchor:safe.trailingAnchor],
        [scroll.bottomAnchor constraintEqualToAnchor:safe.bottomAnchor],
        [content.widthAnchor constraintEqualToAnchor:frame.widthAnchor],
        [items.topAnchor constraintEqualToAnchor:content.topAnchor constant:16],
        [items.bottomAnchor constraintEqualToAnchor:content.bottomAnchor constant:-20],
        [items.centerXAnchor constraintEqualToAnchor:content.centerXAnchor],
        [items.widthAnchor constraintLessThanOrEqualToConstant:540],
        [items.widthAnchor constraintLessThanOrEqualToAnchor:frame.widthAnchor constant:-32],
        width,
    ]];
    [self refresh];
}

- (void)viewWillAppear:(BOOL)animated {
    [super viewWillAppear:animated];
    [self.navigationController setToolbarHidden:YES animated:animated];
    [self refresh];
}

- (void)viewWillDisappear:(BOOL)animated {
    [super viewWillDisappear:animated];
    [self.navigationController setToolbarHidden:NO animated:animated];
}

- (void)refresh {
    LauncherNavigationController *launcher = (LauncherNavigationController *)self.navigationController;
    NSString *profile = PLProfiles.current.selectedProfileName;
    NSString *version = PLProfiles.current.selectedProfile[@"lastVersionId"];
    NSString *automatic = [@"Vanilla " stringByAppendingString:version ?: @""];
    self.profileLabel.text = profile.length && version.length && ![profile isEqualToString:automatic]
        ? [NSString stringWithFormat:NSLocalizedString(@"%@ · %@", nil), profile, version]
        : (version.length ? version : NSLocalizedString(@"Choose a version to play", nil));
    self.statusLabel.text = launcher.progressText.text.length ? launcher.progressText.text
        : NSLocalizedString(@"Java Edition uses JIT with its bundled runtime.", nil);
    self.progressView.hidden = !launcher.downloadingGame;
    NSProgress *progress = launcher.progressViewMain.observedProgress;
    if (self.progressView.observedProgress != progress) self.progressView.observedProgress = progress;
    [self.playButton setTitle:launcher.downloadingGame ? NSLocalizedString(@"Download details", nil)
        : NSLocalizedString(@"Play", nil) forState:UIControlStateNormal];
    self.playButton.enabled = launcher.canPlay;
    self.playButton.alpha = self.playButton.enabled ? 1 : 0.55;
    NSString *name = BaseAuthenticator.current.authData[@"username"];
    [self.accountButton setTitle:name.length ? [NSString stringWithFormat:NSLocalizedString(@"Accounts · %@", nil), name]
        : NSLocalizedString(@"Accounts", nil) forState:UIControlStateNormal];
}

- (void)play:(UIButton *)sender {
    LauncherNavigationController *launcher = (LauncherNavigationController *)self.navigationController;
    if (!PLProfiles.current.selectedProfile) [self chooseVersion];
    else [launcher performInstallOrShowDetails:sender];
}

- (void)chooseVersion {
    HorizonVanillaReleaseList *list = [[HorizonVanillaReleaseList alloc] initWithStyle:UITableViewStyleInsetGrouped];
    list.title = NSLocalizedString(@"Choose version", nil);
    list.releases = HorizonVanillaReleases();
    if (!list.releases.count) {
        UIAlertController *alert = [UIAlertController alertControllerWithTitle:list.title
            message:NSLocalizedString(@"The release list is missing. Open Library to manage your installed profiles.", nil)
            preferredStyle:UIAlertControllerStyleAlert];
        [alert addAction:[UIAlertAction actionWithTitle:NSLocalizedString(@"OK", nil) style:UIAlertActionStyleCancel handler:nil]];
        [self presentViewController:alert animated:YES completion:nil];
        return;
    }
    [self.navigationController pushViewController:list animated:YES];
}

- (void)accounts:(UIButton *)sender {
    [sidebarViewController showAccountsFrom:sender resumePlay:NO];
}

- (void)library {
    [self.navigationController pushViewController:[LauncherProfilesViewController new] animated:YES];
}

- (void)settings {
    [self.navigationController pushViewController:[LauncherPreferencesViewController new] animated:YES];
}

- (void)openNative {
    HorizonVanillaOpenNative(self);
}
@end
