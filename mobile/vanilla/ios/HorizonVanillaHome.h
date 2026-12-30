// SPDX-License-Identifier: LGPL-3.0-or-later
#import <UIKit/UIKit.h>

NSArray<NSString *> *HorizonVanillaReleases(void);
void HorizonVanillaOpenNative(UIViewController *presenter);

@interface HorizonVanillaHome : UIViewController
- (NSString *)imageName;
- (void)refresh;
@end
