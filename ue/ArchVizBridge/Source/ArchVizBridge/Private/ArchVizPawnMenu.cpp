// SPDX-License-Identifier: MIT
// The pawn's side of the Esc menu (T-601): opening, closing and Quit.

#include "ArchVizPawn.h"

#include "ArchVizMenu.h"
#include "ArchVizSettings.h"
#include "Engine/GameViewportClient.h"
#include "Engine/World.h"
#include "GameFramework/CharacterMovementComponent.h"
#include "GameFramework/PlayerController.h"
#include "Kismet/KismetSystemLibrary.h"
#include "Widgets/SViewport.h"

void AArchVizPawn::SetMenuOpen(bool bOpen)
{
	if (bOpen == bMenuOpen)
	{
		return;
	}
	bMenuOpen = bOpen;
	if (bOpen)
	{
		Reloaded = ArchViz::FLine();
		// T let go of by the menu, and its line with it.
		bSunKey = bSunTurning = false;
		SunLineFor = 0;
		SunLine.Empty();
		Prompt = ArchViz::FPrompt();
		GetCharacterMovement()->StopMovementImmediately();
		ShowMenu(true);
	}
	else
	{
		ArchViz::SaveSensitivity();
		ShowMenu(false);
		PromptIn = 0;
	}
}

void AArchVizPawn::ShowMenu(bool bShow)
{
	UGameViewportClient* Viewport = GetWorld() ? GetWorld()->GetGameViewport() : nullptr;
	APlayerController* Player = Cast<APlayerController>(GetController());
	if (bShow)
	{
		Menu = SNew(SArchVizMenu).Pawn(this);
		OnScreen = Menu;
		if (Viewport)
		{
			Viewport->AddViewportWidgetContent(OnScreen.ToSharedRef(), 10);
		}
	}
	else
	{
		if (Viewport && OnScreen)
		{
			Viewport->RemoveViewportWidgetContent(OnScreen.ToSharedRef());
		}
		OnScreen.Reset();
		Menu.Reset();
	}
	if (Player)
	{
		// A key held as the menu opens or closes is not left down.
		Player->FlushPressedKeys();
		Player->SetShowMouseCursor(bShow);
		if (bShow)
		{
			FInputModeUIOnly Mode;
			Mode.SetWidgetToFocus(OnScreen);
			Player->SetInputMode(Mode);
		}
		else
		{
			Player->SetInputMode(FInputModeGameOnly());
		}
	}
}

TSharedPtr<SWidget> AArchVizPawn::GetMenu() const
{
	return OnScreen;
}

void AArchVizPawn::Quit()
{
	ArchViz::SaveSensitivity();
	if (OnQuit)
	{
		OnQuit();
		return;
	}
	UKismetSystemLibrary::QuitGame(this, Cast<APlayerController>(GetController()), EQuitPreference::Quit, false);
}

void AArchVizPawn::EndPlay(const EEndPlayReason::Type Reason)
{
	// The viewport outlives the world: the menu must not stay on it.
	if (bMenuOpen)
	{
		ArchViz::SaveSensitivity();
		bMenuOpen = false;
		ShowMenu(false);
	}
	Super::EndPlay(Reason);
}
