// SPDX-License-Identifier: MIT

#include "ArchVizPawn.h"

#include "ArchVizMenu.h"
#include "ArchVizSettings.h"
#include "ArchVizViewer.h"
#include "Camera/CameraComponent.h"
#include "Components/CapsuleComponent.h"
#include "Components/InputComponent.h"
#include "GameFramework/CharacterMovementComponent.h"
#include "GameFramework/PlayerController.h"
#include "Misc/App.h"
#include "UnrealClient.h"

namespace
{
	constexpr float Radius = 25;
	constexpr float HalfHeight = 85;
	/** The capsule floats this far above the floor, so it does not rub it. */
	constexpr float Clearance = 2;
	/** 5'-4", the catalog eye height (12.6). */
	constexpr double EyeHeight = 162.56;
	constexpr float WalkSpeed = 250;
	/** How long R waits for a package being written, and between its tries (T-666). */
	constexpr float ReloadWait = 5;
	constexpr float ReloadEvery = 0.25f;
}

AArchVizPawn::AArchVizPawn()
{
	PrimaryActorTick.bCanEverTick = true;
	GetCapsuleComponent()->InitCapsuleSize(Radius, HalfHeight);
	Camera = CreateDefaultSubobject<UCameraComponent>(TEXT("Eye"));
	Camera->SetupAttachment(GetCapsuleComponent());
	Camera->SetRelativeLocation(FVector(0, 0, EyeHeight - HalfHeight - Clearance));
	Camera->bUsePawnControlRotation = true;

	// v1 is one level (spec 1.4): walking is level flight at the floor, which
	// collides with walls and equipment and cannot fall where a plan has no
	// slab.
	UCharacterMovementComponent* Movement = GetCharacterMovement();
	Movement->DefaultLandMovementMode = MOVE_Flying;
	Movement->MaxFlySpeed = WalkSpeed;
	Movement->BrakingDecelerationFlying = 2048;
	Movement->SetPlaneConstraintNormal(FVector::UpVector);
	Movement->bConstrainToPlane = true;
}

void AArchVizPawn::Stand(const FVector& Eye, double FloorZ, double Yaw)
{
	const double Center = FloorZ + HalfHeight + Clearance;
	Camera->SetRelativeLocation(FVector(0, 0, Eye.Z - Center));
	GetCharacterMovement()->StopMovementImmediately();
	GetCharacterMovement()->SetMovementMode(MOVE_Flying);
	const FRotator Facing(0, Yaw, 0);
	SetActorLocationAndRotation(FVector(Eye.X, Eye.Y, Center), Facing, false, nullptr,
		ETeleportType::TeleportPhysics);
	if (AController* Player = GetController())
	{
		Player->SetControlRotation(Facing);
	}
}

namespace
{
	/**
	 * A point inside the outline: the middle of the longest stretch of the line
	 * through the middle of its bounding box (even-odd rule), so a concave
	 * outline cannot give a point in its notch.
	 */
	bool PointInside(const TArray<FVector2D>& Outline, FVector2D& Out)
	{
		if (Outline.Num() < 3)
		{
			return false;
		}
		double MinY = Outline[0].Y, MaxY = Outline[0].Y;
		for (const FVector2D& P : Outline)
		{
			MinY = FMath::Min(MinY, P.Y);
			MaxY = FMath::Max(MaxY, P.Y);
		}
		const double Y = (MinY + MaxY) / 2;
		TArray<double> Crossings;
		for (int32 I = 0; I < Outline.Num(); ++I)
		{
			const FVector2D& A = Outline[I];
			const FVector2D& B = Outline[(I + 1) % Outline.Num()];
			if ((A.Y <= Y) != (B.Y <= Y))
			{
				Crossings.Add(A.X + (Y - A.Y) / (B.Y - A.Y) * (B.X - A.X));
			}
		}
		Crossings.Sort();
		double Best = 0;
		for (int32 I = 0; I + 1 < Crossings.Num(); I += 2)
		{
			if (Crossings[I + 1] - Crossings[I] > Best)
			{
				Best = Crossings[I + 1] - Crossings[I];
				Out = FVector2D((Crossings[I] + Crossings[I + 1]) / 2, Y);
			}
		}
		return Best > 0;
	}
}

void AArchVizPawn::GoToStart()
{
	if (Viewer)
	{
		const ArchViz::FScene& Scene = Viewer->Loaded().Scene;
		const ArchViz::FBookmark* Start = Scene.Bookmarks.FindByPredicate(
			[&](const ArchViz::FBookmark& B) { return B.Id == Scene.WalkStart; });
		if (Start)
		{
			Stand(Start->Eye, Start->FloorZ, Start->Yaw);
			return;
		}
		// Without a walk start, on the first slab (T-405b, DEC-44), facing east.
		for (const ArchViz::FElement& Element : Scene.Elements)
		{
			FVector2D At;
			if (Element.Kind == TEXT("slab") && Element.Collision.Num() > 0 &&
				PointInside(Element.Collision[0].Outline, At))
			{
				const double Floor = Element.Collision[0].ZMax;
				Stand(FVector(At.X, At.Y, Floor + EyeHeight), Floor, 0);
				return;
			}
		}
	}
	Stand(FVector(0, 0, EyeHeight), 0, 0);
}

bool AArchVizPawn::GoToBookmark(int32 Number)
{
	// A number key, with a viewpoint or without, takes the last line away.
	Say(FString());
	if (Waiting() || !Viewer || !Viewer->Loaded().Scene.Bookmarks.IsValidIndex(Number - 1))
	{
		return false;
	}
	const ArchViz::FBookmark& Bookmark = Viewer->Loaded().Scene.Bookmarks[Number - 1];
	Stand(Bookmark.Eye, Bookmark.FloorZ, Bookmark.Yaw);
	Say(Bookmark.Name);
	UpdatePrompt();
	return true;
}

FVector AArchVizPawn::EyeLocation() const
{
	return Camera->GetComponentLocation();
}

bool AArchVizPawn::Focus(TArray<FString>& Slots)
{
	Say(FString());
	if (!Viewer)
	{
		return false;
	}
	FString Element, Face;
	Slots = LookedAt(Element, Face);
	if (Element != Focused || Face != FocusedFace)
	{
		Focused = Element;
		FocusedFace = Face;
		Picked = 0;
	}
	if (Slots.IsEmpty())
	{
		return false;
	}
	// A reload may have taken slots away.
	Picked %= Slots.Num();
	return true;
}

namespace
{
	FString SlotLine(const AArchVizViewer& Viewer, const TArray<FString>& Slots, int32 Picked, const FString& Element)
	{
		FString Out = Viewer.Describe(Slots[Picked], Element);
		if (Slots.Num() > 1)
		{
			Out += FString::Printf(TEXT(" (slot %d of %d)"), Picked + 1, Slots.Num());
		}
		return Out;
	}
}

void AArchVizPawn::Interact()
{
	TArray<FString> Slots;
	if (bMenuOpen || Waiting() || !Focus(Slots))
	{
		return;
	}
	const APlayerController* Player = Cast<APlayerController>(GetController());
	const bool bOnlyThis = Player &&
		(Player->IsInputKeyDown(EKeys::LeftShift) || Player->IsInputKeyDown(EKeys::RightShift));
	FString Said;
	const bool Written = Viewer->Cycle(Slots[Picked], Said, bOnlyThis);
	Say(!Written || !Said.IsEmpty() ? Said : SlotLine(*Viewer, Slots, Picked, Focused), !Written);
	UpdatePrompt();
}

void AArchVizPawn::NextSlot()
{
	TArray<FString> Slots;
	if (!bMenuOpen && !Waiting() && Focus(Slots))
	{
		Picked = (Picked + 1) % Slots.Num();
		Say(SlotLine(*Viewer, Slots, Picked, Focused));
		UpdatePrompt();
	}
}

void AArchVizPawn::ReloadScene()
{
	if (Waiting())
	{
		// R on a load that failed; nothing while one is under way.
		RetryLoad();
		return;
	}
	if (!Viewer)
	{
		return;
	}
	ReloadFor = ReloadWait;
	TryReload(false);
}

void AArchVizPawn::TryReload(bool bLast)
{
	FString Error;
	bool bStillWriting = false;
	if (Viewer->Reload(Error, &bStillWriting))
	{
		Say(TEXT("reloaded"));
		UpdatePrompt();
	}
	else if (bStillWriting && !bLast)
	{
		ReloadIn = ReloadEvery;
		Say(TEXT("the package is being written, trying again"));
		return;
	}
	else
	{
		Say(FString::Printf(TEXT("not reloaded: %s"), *Error), true);
	}
	ReloadFor = 0;
	Reloaded = { Status, bStatusError };
	if (Menu)
	{
		Menu->Refresh();
	}
}

void AArchVizPawn::UpdateReload(float DeltaSeconds)
{
	if (ReloadFor <= 0 || !Viewer)
	{
		return;
	}
	ReloadFor -= DeltaSeconds;
	ReloadIn -= DeltaSeconds;
	if (ReloadFor <= 0 || ReloadIn <= 0)
	{
		TryReload(ReloadFor <= 0);
	}
}

void AArchVizPawn::TakeScreenshot()
{
	if (bMenuOpen || Waiting())
	{
		return;
	}
	FScreenshotRequest::RequestScreenshot(false);
	Say(FString());
}

void AArchVizPawn::Turn(float Value)
{
	if (bMenuOpen || Waiting())
	{
		return;
	}
	// With a sun to move, T takes the mouse from the view (T-565).
	if (SunHeld() && SunScrubs())
	{
		const APlayerController* Player = Cast<APlayerController>(GetController());
		SunMouse(Value, 0, Player->IsInputKeyDown(EKeys::LeftShift) || Player->IsInputKeyDown(EKeys::RightShift));
		return;
	}
	AddControllerYawInput(Value * ArchViz::Sensitivity());
}

void AArchVizPawn::LookUp(float Value)
{
	if (bMenuOpen || Waiting())
	{
		return;
	}
	if (SunHeld() && SunScrubs())
	{
		const APlayerController* Player = Cast<APlayerController>(GetController());
		SunMouse(0, Value, Player->IsInputKeyDown(EKeys::LeftShift) || Player->IsInputKeyDown(EKeys::RightShift));
		return;
	}
	// The player controller's pitch scale is negative.
	AddControllerPitchInput(-Value * ArchViz::Sensitivity());
}

void AArchVizPawn::SetupPlayerInputComponent(UInputComponent* Input)
{
	Super::SetupPlayerInputComponent(Input);
	Input->BindKey(EKeys::E, IE_Pressed, this, &AArchVizPawn::Interact);
	Input->BindKey(EKeys::Q, IE_Pressed, this, &AArchVizPawn::NextSlot);
	Input->BindKey(EKeys::R, IE_Pressed, this, &AArchVizPawn::ReloadScene);
	Input->BindKey(EKeys::P, IE_Pressed, this, &AArchVizPawn::TakeScreenshot);
	Input->BindKey(EKeys::Escape, IE_Pressed, this, &AArchVizPawn::OpenMenu);
	Input->BindKey(EKeys::T, IE_Pressed, this, &AArchVizPawn::SunKeyDown);
	Input->BindKey(EKeys::T, IE_Released, this, &AArchVizPawn::SunKeyUp);
	const FKey Numbers[] = { EKeys::One, EKeys::Two, EKeys::Three, EKeys::Four, EKeys::Five, EKeys::Six,
		EKeys::Seven, EKeys::Eight, EKeys::Nine };
	for (int32 I = 0; I < UE_ARRAY_COUNT(Numbers); ++I)
	{
		FInputKeyBinding Binding(Numbers[I], IE_Pressed);
		Binding.KeyDelegate.GetDelegateForManualSet().BindWeakLambda(this, [this, I]() { GoToBookmark(I + 1); });
		Input->KeyBindings.Add(MoveTemp(Binding));
	}
	// The wheel and Backspace do something only while T is held.
	const auto WhileSunHeld = [this, Input](const FKey& Key, TFunction<void()> Act) {
		FInputKeyBinding Binding(Key, IE_Pressed);
		Binding.KeyDelegate.GetDelegateForManualSet().BindWeakLambda(this, [this, Act]() {
			if (SunHeld())
			{
				Act();
			}
		});
		Input->KeyBindings.Add(MoveTemp(Binding));
	};
	WhileSunHeld(EKeys::MouseScrollUp, [this]() { SunWheel(1); });
	WhileSunHeld(EKeys::MouseScrollDown, [this]() { SunWheel(-1); });
	WhileSunHeld(EKeys::BackSpace, [this]() { SunReset(); });
	Input->BindAxisKey(EKeys::MouseX, this, &AArchVizPawn::Turn);
	Input->BindAxisKey(EKeys::MouseY, this, &AArchVizPawn::LookUp);
}

void AArchVizPawn::Tick(float DeltaSeconds)
{
	Super::Tick(DeltaSeconds);
	if (Waiting())
	{
		// The time that passed: the world's own delta is capped, and the first frames are long.
		UpdateScreen(static_cast<float>(FApp::GetDeltaTime()));
		return;
	}
	FrameSeconds = FMath::Lerp(FrameSeconds, static_cast<double>(FApp::GetDeltaTime()), 0.05);
	UpdateReload(DeltaSeconds);
	const APlayerController* Player = Cast<APlayerController>(GetController());
	if (!Player)
	{
		return;
	}
	if (bMenuOpen)
	{
		// The line of a key still runs out; nothing else listens.
		UpdateLine(DeltaSeconds);
		return;
	}
	SunKeyHeld(static_cast<float>(FApp::GetDeltaTime()));
	UpdateSunLine(SunHeld(), DeltaSeconds);
	UpdateLine(DeltaSeconds);
	PromptIn -= DeltaSeconds;
	if (PromptIn <= 0)
	{
		PromptIn = 0.1f;
		UpdatePrompt();
	}
	const FRotationMatrix Facing(FRotator(0, GetViewRotation().Yaw, 0));
	const auto Down = [&](const FKey& Key) { return Player->IsInputKeyDown(Key) ? 1.0f : 0.0f; };
	AddMovementInput(Facing.GetUnitAxis(EAxis::X), Down(EKeys::W) - Down(EKeys::S));
	AddMovementInput(Facing.GetUnitAxis(EAxis::Y), Down(EKeys::D) - Down(EKeys::A));
}
