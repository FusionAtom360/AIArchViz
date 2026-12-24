// SPDX-License-Identifier: MIT
// The menu's frame and keys; its tabs are in ArchVizMenuProject.cpp,
// ArchVizMenuLight.cpp, ArchVizMenuDisplay.cpp and ArchVizMenuControls.cpp.

#include "ArchVizMenu.h"

#include "ArchVizMenuStyle.h"
#include "ArchVizPawn.h"
#include "ArchVizViewer.h"
#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "Misc/Paths.h"
#include "Widgets/Layout/SBackgroundBlur.h"
#include "Widgets/Layout/SDPIScaler.h"
#include "Widgets/Layout/SScrollBox.h"
#include "Widgets/SNullWidget.h"
#include "Widgets/SOverlay.h"

using namespace ArchViz::MenuStyle;

namespace
{
	/** The keys of the viewpoints. */
	const FKey Numbers[] = { EKeys::One, EKeys::Two, EKeys::Three, EKeys::Four, EKeys::Five, EKeys::Six,
		EKeys::Seven, EKeys::Eight, EKeys::Nine };
}

void SArchVizMenu::Construct(const FArguments& Args)
{
	Pawn = Args._Pawn;
	ChildSlot
	[
		SNew(SDPIScaler)
		.DPIScale(this, &SArchVizMenu::Scale)
		[
			SNew(SOverlay)
			+ SOverlay::Slot()
			[
				SAssignNew(Blur, SBackgroundBlur)
				.Tag(TEXT("Blur"))
				.Visibility(EVisibility::HitTestInvisible)
				.BlurStrength_Lambda([this]() { return 9 * Scale() * GetTickSpaceGeometry().Scale; })
				[
					SNullWidget::NullWidget
				]
			]
			+ SOverlay::Slot()
			[
				SAssignNew(Dim, SImage)
				.Tag(TEXT("Dim"))
				.Visibility(EVisibility::HitTestInvisible)
				.Image(White())
				.ColorAndOpacity(FSlateColor(FLinearColor(0, 0, 0, 0.28f)))
			]
			+ SOverlay::Slot()
			.HAlign(HAlign_Right)
			[
				SAssignNew(Panel, SBox)
				.WidthOverride(360)
			]
		]
	];
	Refresh();
}

float SArchVizMenu::Scale() const
{
	FVector2D Size = FVector2D::ZeroVector;
	if (GEngine && GEngine->GameViewport)
	{
		GEngine->GameViewport->GetViewportSize(Size);
	}
	// The viewport scales its widgets by a curve of its own; that is taken
	// out, so that the menu is as large as the walking view's text.
	const float Outer = GetTickSpaceGeometry().Scale;
	return FMath::Max(1.0f, static_cast<float>(Size.Y / 720)) / (Outer > 0 ? Outer : 1);
}

void SArchVizMenu::Refresh()
{
	if (!Pawn.IsValid() || !Panel)
	{
		return;
	}
	// A slider rebuilt while held never says it was let go.
	SetAdjusting(false);
	if (LampList)
	{
		LampScrolled = LampList->GetScrollOffset();
		LampList.Reset();
	}
	const auto Content = [this]() {
		switch (Pawn->MenuTab())
		{
		case ArchViz::EMenuTab::Light:
			return LightTab();
		case ArchViz::EMenuTab::Display:
			return DisplayTab();
		case ArchViz::EMenuTab::Controls:
			return ControlsTab();
		default:
			return ProjectTab();
		}
	};
	if (List)
	{
		Scrolled = List->GetScrollOffset();
		List.Reset();
	}
	Panel->SetContent(
		SNew(SBorder)
		.BorderImage(White())
		.BorderBackgroundColor(FSlateColor(Color(0x1b1b1b, 0.94f)))
		.Padding(0)
		[
			SNew(SVerticalBox)
			+ SVerticalBox::Slot().AutoHeight().Padding(20, 0)[ Header() ]
			+ SVerticalBox::Slot().AutoHeight().Padding(20, 0)[ Tabs() ]
			+ SVerticalBox::Slot().FillHeight(1).Padding(20, 0)[ Content() ]
			+ SVerticalBox::Slot().AutoHeight()[ Docked() ]
		]);
}

void SArchVizMenu::SetAdjusting(bool bHeld)
{
	const EVisibility Behind = bHeld ? EVisibility::Collapsed : EVisibility::HitTestInvisible;
	if (Blur && Dim)
	{
		Blur->SetVisibility(Behind);
		Dim->SetVisibility(Behind);
	}
}

TSharedRef<SWidget> SArchVizMenu::Header()
{
	const AArchVizViewer* Viewer = Pawn->GetViewer();
	FString Name = Viewer ? Viewer->Loaded().Scene.ProjectName : FString();
	if (Name.IsEmpty() && Viewer)
	{
		Name = FPaths::GetCleanFilename(Viewer->Folder());
	}
	return SNew(SBox)
		.HeightOverride(60)
		.Padding(FMargin(0, 6, 0, 0))
		[
			SNew(SHorizontalBox)
			+ SHorizontalBox::Slot().FillWidth(1).VAlign(VAlign_Center)
			[
				SNew(SBox).Clipping(EWidgetClipping::ClipToBounds)[ Text(Name, Bright, 18, true) ]
			]
			+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(8, 3, 0, 0)
			[
				Text(TEXT("Paused"), Muted, 11)
			]
		];
}

TSharedRef<SWidget> SArchVizMenu::Tabs()
{
	const TSharedRef<SHorizontalBox> Row = SNew(SHorizontalBox);
	const TPair<const TCHAR*, ArchViz::EMenuTab> Working[] = {
		{ TEXT("Project"), ArchViz::EMenuTab::Project },
		{ TEXT("Light"), ArchViz::EMenuTab::Light },
		{ TEXT("Display"), ArchViz::EMenuTab::Display },
		{ TEXT("Controls"), ArchViz::EMenuTab::Controls },
	};
	for (const auto& Tab : Working)
	{
		const bool bSelected = Pawn->MenuTab() == Tab.Value;
		Row->AddSlot().AutoWidth()
		[
			SNew(SBox)
			.WidthOverride(80)
			.HeightOverride(26)
			[
				SNew(SButton)
				.Tag(FName(*(FString(TEXT("Tab")) + Tab.Key)))
				.ButtonStyle(bSelected ? &Button(true) : &Bare())
				.IsFocusable(false)
				.ContentPadding(0)
				.HAlign(HAlign_Center)
				.VAlign(VAlign_Center)
				.OnClicked_Lambda([this, Value = Tab.Value]() {
					if (Pawn.IsValid())
					{
						Pawn->SetMenuTab(Value);
						Refresh();
					}
					return FReply::Handled();
				})
				[
					Text(Tab.Key, bSelected ? Bright : Plain)
				]
			]
		];
	}
	return SNew(SVerticalBox)
		+ SVerticalBox::Slot().AutoHeight()[ Row ]
		+ SVerticalBox::Slot().AutoHeight()[ Line() ];
}

TSharedRef<SWidget> SArchVizMenu::Docked()
{
	const TWeakObjectPtr<AArchVizPawn> Player = Pawn;
	return SNew(SVerticalBox)
		+ SVerticalBox::Slot().AutoHeight()[ Line() ]
		+ SVerticalBox::Slot().AutoHeight().Padding(20, 15, 20, 16)
		[
			SNew(SBox)
			.HeightOverride(28)
			[
				SNew(SHorizontalBox)
				+ SHorizontalBox::Slot().FillWidth(1)
				[
					SNew(SButton)
					.Tag(TEXT("Resume"))
					.ButtonStyle(&Button(true))
					.IsFocusable(false)
					.ContentPadding(0)
					.HAlign(HAlign_Center)
					.VAlign(VAlign_Center)
					.OnClicked_Lambda([Player]() {
						if (Player.IsValid())
						{
							Player->SetMenuOpen(false);
						}
						return FReply::Handled();
					})
					[
						SNew(SHorizontalBox)
						+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)[ Text(TEXT("Resume"), Bright) ]
						+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(14, 0, 0, 0)[ Key(TEXT("Esc")) ]
					]
				]
				+ SHorizontalBox::Slot().AutoWidth().Padding(8, 0, 0, 0)
				[
					SNew(SBox)
					.WidthOverride(106)
					[
						SNew(SButton)
						.Tag(TEXT("Quit"))
						.ButtonStyle(&Button(false))
						.IsFocusable(false)
						.ContentPadding(0)
						.HAlign(HAlign_Center)
						.VAlign(VAlign_Center)
						.OnClicked_Lambda([Player]() {
							if (Player.IsValid())
							{
								Player->Quit();
							}
							return FReply::Handled();
						})
						[
							Text(TEXT("Quit"), Bright)
						]
					]
				]
			]
		];
}

void SArchVizMenu::Go(int32 Number)
{
	AArchVizPawn* Player = Pawn.Get();
	const AArchVizViewer* Viewer = Player ? Player->GetViewer() : nullptr;
	if (Viewer && Viewer->Loaded().Scene.Bookmarks.IsValidIndex(Number - 1))
	{
		Player->SetMenuOpen(false);
		Player->GoToBookmark(Number);
	}
}

FReply SArchVizMenu::OnKeyDown(const FGeometry&, const FKeyEvent& Event)
{
	if (!Pawn.IsValid() || Event.IsRepeat())
	{
		return FReply::Unhandled();
	}
	if (Event.GetKey() == EKeys::Escape)
	{
		Pawn->SetMenuOpen(false);
		return FReply::Handled();
	}
	if (Event.GetKey() == EKeys::R)
	{
		Pawn->ReloadScene();
		return FReply::Handled();
	}
	for (int32 I = 0; I < UE_ARRAY_COUNT(Numbers); ++I)
	{
		if (Event.GetKey() == Numbers[I])
		{
			Go(I + 1);
			return FReply::Handled();
		}
	}
	return FReply::Unhandled();
}

FReply SArchVizMenu::OnMouseButtonDown(const FGeometry&, const FPointerEvent&)
{
	// A click beside the buttons leaves the keys with the menu.
	return FReply::Handled().SetUserFocus(AsShared());
}
